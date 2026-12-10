"""Create an unsigned development CLI archive for *this* OS, then test its extracted executable."""
import argparse
import concurrent.futures
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import struct
import subprocess
import tempfile
import wave
import zipfile

def sha(data): return hashlib.sha256(data).hexdigest()

def package(src, out, revision):
    assert re.fullmatch('[0-9a-f]{40}',revision)
    repo=Path(__file__).resolve().parents[3]
    exe='kakalist.exe' if os.name=='nt' else 'kakalist'
    system=platform.system().lower()
    assert system in ('windows','darwin','linux')
    arch=platform.machine().lower(); assert re.fullmatch('[a-z0-9_]+',arch)
    data={exe:src.read_bytes(),'LICENSE':(repo/'LICENSE').read_bytes(),'README.txt':(
        'Kakalist unsigned development CLI, not the original graphical app.\n'
        'Extract to your own directory. Run kakalist --help (Windows: .\\kakalist.exe --help).\n'
        'Use kakalist library import path/to/mix.m3u, then kakalist library list.\n'
        'Import stores playlist metadata; it does not copy music. Keep audio in the playlist directory.\n'
        'CLI playback needs ffprobe and ffplay on PATH; these programs are not bundled.\n'
        'Use a private per-user profile, never a shared folder. Optional override: KAKALIST_LIBRARY_DIR.\n'
        'No installer, system integration, auto-update or signing. This build is for testing.\n'
        f'Corresponding source and pinned Cargo.lock: https://github.com/PastaHimself/Kakalist/tree/{revision}/rust/player\n'
    ).encode()}
    data['manifest.json']=(json.dumps({'format':1,'platform':system,'arch':arch,'sourceRevision':revision,
        'sha256':{n:sha(b) for n,b in sorted(data.items())}},sort_keys=True,indent=2)+'\n').encode()
    out.mkdir(parents=True,exist_ok=True); path=out/f'kakalist-offline-{system}-{arch}.zip'
    if path.exists(): raise FileExistsError(path)
    with zipfile.ZipFile(path,'x',compression=zipfile.ZIP_DEFLATED,compresslevel=9) as z:
        for n,b in sorted(data.items()):
            item=zipfile.ZipInfo(n,(1980,1,1,0,0,0));item.create_system=3
            item.external_attr=(stat.S_IFREG|(0o755 if n==exe else 0o644))<<16
            item.compress_type=zipfile.ZIP_DEFLATED; z.writestr(item,b)
    (out/(path.name+'.sha256')).write_text(sha(path.read_bytes())+'  '+path.name+'\n',encoding='ascii')
    return path,exe

def smoke(archive,exe,with_audio):
    with tempfile.TemporaryDirectory(prefix='kakalist-package-') as temp:
        root=Path(temp).resolve(); unpack=root/'Extracted app'; unpack.mkdir()
        with zipfile.ZipFile(archive) as z:
            assert set(z.namelist())=={exe,'README.txt','LICENSE','manifest.json'}
            manifest=json.loads(z.read('manifest.json'))
            for name,digest in manifest['sha256'].items(): assert sha(z.read(name))==digest
            z.extractall(unpack)
            bin=unpack/exe; bin.chmod(z.getinfo(exe).external_attr>>16&0o777)
        env={**os.environ,'KAKALIST_LIBRARY_DIR':str(root/'Private profile'),'SDL_AUDIODRIVER':'dummy','SDL_AUDIO_DRIVER':'dummy'}
        def go(*args,input=None,ok=True):
            result=subprocess.run([str(bin),*map(str,args)],input=input,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env,cwd=root,timeout=30)
            assert (result.returncode==0)==ok,(args,result.returncode,result.stderr[:600])
            return result.stdout.decode('utf-8')
        assert 'Kakalist' in go('--help')
        media=root/'音楽 & space'; media.mkdir(); audio=media/'Café + fixture.wav'
        with wave.open(str(audio),'wb') as f:
            f.setparams((1,2,16000,0,'NONE','not compressed'))
            f.writeframes(b''.join(struct.pack('<h',int(12000*math.sin(n*0.1))) for n in range(4000)))
        m=media/'Résumé.m3u8'; original=('#EXTM3U\n'+(audio.name+'\n')*3).encode()
        m.write_bytes(b'\xef\xbb\xbf'+original)
        sid=go('library','import',m).split('\t')[0]; assert re.fullmatch('[0-9a-f]{64}',sid)
        assert go('library','import',m).startswith(sid+'\t')
        assert go('library','list').count(sid)==1
        assert len(go('library','inspect',sid).splitlines())==3
        copy=media/'roundtrip.m3u8';go('library','export',sid,copy)
        go('library','export',sid,copy,ok=False);m.unlink()
        if with_audio:
            assert shutil.which('ffprobe') and shutil.which('ffplay'), 'audio checks require real FFmpeg tools'
            go('library','play',sid)
        # These are caller observations (not acoustic proof); validate locks and restored duplicate after real process termination.
        chan=subprocess.Popen([str(bin),'bridge-app-session-v1'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env)
        try:
            chan.stdin.write(f'start {sid} 2\n'.encode());chan.stdin.flush()
            with concurrent.futures.ThreadPoolExecutor(max_workers=1) as reader:
                pending=reader.submit(chan.stdout.readline)
                try:first=pending.result(timeout=15).split()
                except concurrent.futures.TimeoutError:
                    chan.kill();raise AssertionError('session did not acquire a lease within 15s')
            assert first[:5]==[b'v1',sid.encode(),b'2',b'3',b'1'],first
            go('bridge-app-session-v1',input=f'start {sid} 0\n'.encode(),ok=False)
            out,err=chan.communicate(b'open 1 10000\nsample 1 3200 1\nclose\n',timeout=20)
            assert chan.returncode==0 and out.splitlines()==[b'ok 1',b'ok 1',b'ok'],(out,err)
        finally:
            if chan.poll() is None: chan.kill();chan.wait()
        state=go('bridge-app-session-v1',input=b'restore\nclose\n').splitlines()[0].split()
        assert state[:8]==['v1',sid,'2','3','1','3200','10000','1'],state
        go('library','archive',sid)
        assert sid in go('library','archived') and sid not in go('library','list')
        go('bridge-app-session-v1',input=b'restore\nclose\n',ok=False)
        go('library','restore',sid)
        assert go('bridge-app-session-v1',input=b'restore\nclose\n').splitlines()[0].split()[:8]==state[:8]
        audio.unlink()
        go('library','play',sid,ok=False)
        go('bridge-app-session-v1',input=b'restore\nclose\n',ok=False)
        print(f'{platform.system()} {platform.machine()}: extracted CLI, Unicode import/export, replace, lease, restart, duplicate #3 at 3200 ms, missing media rejected. External decoder exercised: {with_audio}')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('binary',type=Path);p.add_argument('output',type=Path);p.add_argument('sha');p.add_argument('--audio',action='store_true');a=p.parse_args()
    path,exe=package(a.binary,a.output,a.sha)
    with tempfile.TemporaryDirectory() as tmp:
        second,_=package(a.binary,Path(tmp),a.sha); assert sha(second.read_bytes())==sha(path.read_bytes()),'nonrepeatable archive bytes'
    smoke(path,exe,a.audio);print(path,sha(path.read_bytes()))
