"""Pure contract tests, no emulator, installer, clock delays or network."""
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import pair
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
        dump = f'path: {path}\n  x86_64: [status=speed-profile] [reason=install-dm] [primary-abi]\n'
        self.assertEqual(p.art(dump,path), ('x86_64','speed-profile','install-dm'))
        for bad in (dump*2, dump.replace('x86_64','arm64'), dump.replace('install-dm','install'),
                    dump.replace('speed-profile','verify'), dump.replace('/p/','/q/'),
                    dump + 'arm64: [status=verify] [reason=install-dm]'):
            with self.assertRaises(ValueError):
                p.art(bad,path)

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
            status = p.STATUS
            rows.append(dict(case=case,chosen=case,sha='a',arm=arm,dm=arm,pid=3,end_pid=3,
                             am_ms=537,observed_upper_ms=1300,top=top,settled=top,
                             before=status,after=status, frames={'total_frames':4}))
        hashes = dict(A='A',B='B')
        p.check_pair(rows,'a',hashes)
        for bad in (dict(sha='b'),dict(pid=8),dict(after=('x86_64','speed-profile','install')),dict(dm='B'),dict(arm='B'),
                    dict(chosen='mixed-art'),dict(am_ms=1301),dict(settled=(top[0],((1,10,20),)))):
            with self.assertRaises(ValueError):
                p.check_pair([rows[0]|bad]+rows[1:],'a',hashes)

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

    def test_r8_and_only_five_additions(self):
        rows = ['p.Target -> q.T:\n']
        for name, owner in pair.TARGETS.items():
            rows.append(f'  void com.metrolist.shared.ui.{owner}.{name}():1 -> {name}\n')
        rules = pair.target_rules(rows)
        added = sorted(r+'()V' for r in rules)
        stock = ['HLq/T;->other()V']
        pair.exact_delta(stock, stock+added, rules)
        for bad in (added, stock+added[:-1], stock+added+stock,
                    stock+[s.replace('HSP','HP') for s in added],
                    stock+added+['HLq/T;->other2()V']):
            with self.assertRaises(ValueError):
                pair.exact_delta(stock, bad, rules)
        for bad in (rows[:-1], rows+['p.Second -> q.U:\n',rows[-1]]):
            with self.assertRaises(ValueError):
                pair.target_rules(bad)

    def test_no_swapped_or_missing_sidecar(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            for k in 'AB':
                (root/k).mkdir()
                (root/k/'base.dm').write_bytes(k.encode())
            hashes = {k:p.fingerprint(k.encode()) for k in 'AB'}
            receipt = dict(apk='a',dm=hashes,rows=dict(A=30,B=35))
            for bad in (dict(apk='b'),dict(rows=dict(A=30,B=36)),
                        dict(dm=dict(A=hashes['A'],B=hashes['A']))):
                (root/'pair.json').write_text(json.dumps(receipt|bad))
                with self.assertRaises(ValueError):
                    p.verify_pair(root,'a')
            (root/'pair.json').write_text(json.dumps(receipt))
            self.assertEqual(p.verify_pair(root,'a'),hashes)
            (root/'A'/'base.dm').write_bytes(b'B')
            with self.assertRaises(ValueError):
                p.verify_pair(root,'a')

    def test_refuse_wrong_installed_bytes(self):
        path = '/data/app/p/base.apk'
        for a,b in [('one','two'),('bad','two'),('one','bad')]:
            with patch.object(p,'shell',side_effect=['package:'+path,a+'  '+path,b+'  /data/app/p/base.dm']):
                if (a,b) == ('one','two'):
                    self.assertEqual(p.installed('one','two'),path)
                else:
                    with self.assertRaises(ValueError):
                        p.installed('one','two')

    def test_verify_install_before_launch(self):
        path = '/data/app/p/base.apk'
        with TemporaryDirectory() as tmp:
            apk, dm = Path(tmp)/'base.apk', Path(tmp)/'base.dm'
            apk.write_bytes(b'1')
            dm.write_bytes(b'2')
            for reason in ('install-dm','install','cmdline'):
                dump = f'path: {path}\n  x86_64: [status=speed-profile] [reason={reason}]\n'
                with patch.object(p,'shell',side_effect=['',dump]), patch.object(p,'installed',return_value=path), \
                        patch.object(p,'adb',return_value='Success') as adb:
                    args = (apk,dm,pair.digest(apk),pair.digest(dm))
                    if reason == 'install-dm':
                        self.assertEqual(p.install(*args),path)
                    else:
                        with self.assertRaises(ValueError):
                            p.install(*args)
                    adb.assert_called_once_with('install-multiple',str(apk),str(dm),timeout=120)
            with patch.object(p,'shell',return_value='package:'+p.PKG), patch.object(p,'adb') as adb:
                with self.assertRaises(ValueError):
                    p.install(*args)
                adb.assert_not_called()
