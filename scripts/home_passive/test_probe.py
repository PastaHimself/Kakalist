"""Pure contract tests, no emulator, installer, clock delays or network."""
import io
import struct
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
import zipfile
import zlib

import probe as p
from test_verify import base


def node(label, y=0, **kw):
    return ET.Element('node', {'package':p.PKG, 'text':label, 'bounds':f'[0,{y}][480,{y+42}]', **kw})


def profile_apk(bad=False):
    data = io.BytesIO()
    with zipfile.ZipFile(data,'w') as archive:
        dex = bytearray(b'dex\n039\0' + bytes(104))
        struct.pack_into('<I', dex, 88, 8)
        archive.writestr('classes.dex', dex)
        archive.writestr('AndroidManifest.xml',b'synthetic')
        key = b'base.apk'
        content = struct.pack('<HHIII', len(key),0,0,zlib.crc32(dex)^bad,8) + key + b'\x01\x00'
        for ext, head, raw in [('prof',b'pro\x00010\0\x01',content),('profm',b'prm\x00002\0\x01\x00',b'meta')]:
            body = zlib.compress(raw)
            archive.writestr('assets/dexopt/baseline.'+ext,head+struct.pack('<II',len(raw),len(body))+body)
    data.seek(0)
    return data


class Probe(unittest.TestCase):
    def test_art(self):
        path = '/data/app/p/base.apk'
        dump = f'path: {path}\n  x86_64: [status=speed-profile] [reason=cmdline] [primary-abi]\n'
        self.assertEqual(p.art(dump,path,'speed-profile'), ('x86_64','speed-profile','cmdline'))
        for bad in (dump*2, dump.replace('x86_64','arm64'), dump.replace('cmdline','install'),
                    dump.replace('speed-profile','verify'), dump.replace('/p/','/q/'),
                    dump + 'arm64: [status=verify] [reason=cmdline]'):
            with self.assertRaises(ValueError):
                p.art(bad,path,'speed-profile')

    def test_profile(self):
        self.assertEqual(p.profiles(profile_apk())['profiled_dex'],1)
        with self.assertRaises(ValueError):
            p.profiles(profile_apk(True))

    def test_manifest(self):
        xml = base.replace('</application>',f'<receiver android:name="{p.RECEIVER}" android:exported="true" android:permission="android.permission.DUMP"/></application>')
        p.check_manifest(xml)
        for bad in (base, xml.replace('DUMP','OTHER'),xml.replace('receiver ','receiver android:enabled="false" ')):
            with self.assertRaises(ValueError):
                p.check_manifest(bad)

    def test_pick(self):
        btn={'class':'android.widget.Button','enabled':'true','clickable':'true'}
        options = [node(p.BUTTON.upper(),70,**btn),node(p.ART,160,**btn)]
        for idx,case in enumerate(p.CASES):
            self.assertEqual(p.selection(options,'fixture','fixture',case), (p.bounds(options[idx]),case))
            with self.assertRaises(ValueError):
                p.selection(options,'main','fixture',case)
        p.selection([node(p.READY)],'fixture','fixture')
        for wrong in ('Not prepared.', 'Ready.', 'App crashed'):
            with self.assertRaises(ValueError):
                p.selection([node(wrong)],'fixture','fixture')

    def test_parity(self):
        root = node('',scrollable='true')
        root.set('bounds','[0,0][540,960]')
        for i,k in enumerate(['Kakalist','Home','Bench chip 0, chip','Bench track 001','Bench track 002']):
            root.append(node(k,60*i))
        top = p.endpoint(list(root.iter()),'main','main')
        for bad in ('Bench track 003', 'Other'):
            root[-1].set('text',bad)
            with self.assertRaises(ValueError):
                p.endpoint(list(root.iter()),'main','main')
        rows=[]
        for case,arm in p.ORDER:
            status = ('x86_64', p.TIER[arm], 'cmdline')
            rows.append(dict(case=case,chosen=case,sha='a',arm=arm,pid=3,end_pid=3,
                             am_ms=537,observed_upper_ms=1300,top=top,settled=top,
                             before=status,after=status, frames={'total_frames':4}))
        p.check_pair(rows,'a')
        for bad in (dict(sha='b'),dict(pid=8),dict(after=rows[1]['after']),dict(arm='B'),
                    dict(chosen='mixed-art'),dict(am_ms=1301),dict(settled=(top[0],((1,10,20),)))):
            with self.assertRaises(ValueError):
                p.check_pair([rows[0]|bad]+rows[1:],'a')

    def test_frames(self):
        data = (f'** Graphics info for pid 6 [{p.PKG}] **\nTotal frames rendered: 2\nJanky frames: 1\n'
                'MainActivity\n---PROFILEDATA---\nFlags,IntendedVsync,FrameCompleted,\n'
                '0,10000000,40000000,\n0,50000000,64000000,\n---PROFILEDATA---\n')
        self.assertEqual(p.activity_frames(data,6)['peak_recorded_ms'],30.0)
        for bad in (data*2,data.replace('pid 6','pid 7'),data.replace('40000000','0')):
            with self.assertRaises(ValueError):
                p.activity_frames(bad,6)

    def test_local_refusal(self):
        with patch.dict(p.os.environ,{},clear=True),patch.object(p,'adb') as adb:
            with self.assertRaises(ValueError):
                p.run()
            adb.assert_not_called()

    def test_art_command_grammar(self):
        path = '/data/app/p/base.apk'
        for expected in ('verify','speed-profile'):
            dump = f'path: {path}\n  x86_64: [status={expected}] [reason=cmdline] [primary-abi]\n'
            for clear, result, ok in [('Profiles cleared\n',1,True), ('',1,False), ('Success',1,False),
                                      ('Profiles cleared',2,False), ('Profiles cleared',11,False)]:
                with patch.object(p,'shell',side_effect=[clear,f'Broadcast completed: result={result}\n',dump]), \
                        patch.object(p,'stop'), patch.object(p,'adb',return_value='Success') as adb:
                    if ok:
                        self.assertEqual(p.compile_tier(path,expected), ('x86_64',expected,'cmdline'))
                        adb.assert_called_once_with('shell','cmd','package','compile','-f','-m',expected,p.PKG,timeout=120)
                    else:
                        with self.assertRaises(ValueError):
                            p.compile_tier(path,expected)
                        adb.assert_not_called()
