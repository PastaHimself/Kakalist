"""Create an unsigned development CLI archive for *this* OS, then test its extracted executable."""
import csv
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

def launcher():
    if os.name=="nt":return "Open Kakalist.cmd", b'@echo off\r\n"%~dp0kakalist.exe" start\r\n'
    name="Open Kakalist.command" if platform.system()=="Darwin" else "open-kakalist.sh"
    return name,b'#!/bin/sh\nbase=$(dirname "$0") || exit 1\nexec "$base/kakalist" start\n'

def package(src, out, revision):
    assert re.fullmatch('[0-9a-f]{40}',revision)
    repo=Path(__file__).resolve().parents[3]
    exe='kakalist.exe' if os.name=='nt' else 'kakalist'
    system=platform.system().lower()
    assert system in ('windows','darwin','linux')
    arch=platform.machine().lower(); assert re.fullmatch('[a-z0-9_]+',arch)
    launch,script=launcher()
    data={launch:script,exe:src.read_bytes(),'LICENSE':(repo/'LICENSE').read_bytes(),'README.txt':(
        'Kakalist unsigned development CLI, not the original graphical app.\n'
        f'Open {launch} in your terminal for the keyboard-driven Library. This is not a graphical installer.\n'
        'I import, B browse, P play, E export CSV, Q quit. No developer environment variables needed.\n'
        'Spreadsheet-safe CSV stores four text-prefixed fields: path, title, artist and album. Reimport restores exact text. Duration/comments are not CSV fields.\n'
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
            item.external_attr=(stat.S_IFREG|(0o755 if n in (exe,launch) else 0o644))<<16
            item.compress_type=zipfile.ZIP_DEFLATED; z.writestr(item,b)
    (out/(path.name+'.sha256')).write_text(sha(path.read_bytes())+'  '+path.name+'\n',encoding='ascii')
    return path,exe

def smoke(archive,exe,with_audio):
    with tempfile.TemporaryDirectory(prefix='kakalist-package-') as temp:
        root=Path(temp).resolve(); unpack=root/'Extracted app'; unpack.mkdir()
        with zipfile.ZipFile(archive) as z:
            assert set(z.namelist())=={exe,launcher()[0],'README.txt','LICENSE','manifest.json'}
            manifest=json.loads(z.read('manifest.json'))
            for name,digest in manifest['sha256'].items(): assert sha(z.read(name))==digest
            z.extractall(unpack)
            launch=unpack/launcher()[0];launch.chmod(0o755)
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
        # Simulate a fresh OS account/profile: standard OS storage locations only (no Kakalist env).
        fresh={k:v for k,v in os.environ.items() if not k.startswith("KAKALIST_")}
        home=root/"Fresh account";home.mkdir();fresh.update(HOME=str(home),XDG_DATA_HOME=str(home/"data"),LOCALAPPDATA=str(home/"data"),SDL_AUDIODRIVER="dummy",SDL_AUDIO_DRIVER="dummy")
        launch_cmd=[str(launch)] if os.name!="nt" else [os.environ["COMSPEC"],"/D","/C",launch.name]
        def interact(lines,extra=None):
            proc=subprocess.run(launch_cmd,input=("\n".join(map(str,lines))+"\n").encode(),cwd=unpack,env={**fresh,**(extra or {})},capture_output=True,timeout=40)
            assert proc.returncode==0,(proc.returncode,proc.stderr)
            return proc.stdout.decode("utf-8"),proc.stderr.decode("utf-8",errors="replace")
        source=media/"00 Input.tsv"; export=media/"01 Roundtrip.csv";export2=media/"02 Roundtrip.csv"
        musicrows=[[audio.name,'=4+2','芸術家','@formula'],[audio.name,'line 1\r\n"quote", line 2',"'artist",'-2'],[audio.name,'text:literal','+comma,','  =1']]
        with source.open('w',encoding="utf-16",newline="") as f:
            w=csv.writer(f,delimiter="\t");w.writerow(["path","title","artist","album"]);w.writerows(musicrows)
        lines=["I",source,"1 2 3 4","Y","Y","B","1","E",export]
        if with_audio:lines+=["P","3"]
        text,err=interact(lines+["Q"])
        assert "Saved 3 tracks" in text and "Saved spreadsheet-safe CSV." in text and "Action failed" not in text,(text,err)
        if with_audio:assert "Playback finished." in text,(text,err)
        with export.open(newline='',encoding='utf8') as f:rows=list(csv.reader(f))
        assert rows[1:]==[["text:"+v for v in r] for r in musicrows],rows
        # A second OS process reimports the guarded format and reexports; every byte is identical.
        text,err=interact(["I",export,"Y","E",export2,"E",export2,"Q"]);assert "Saved 3 tracks" in text and "Action failed" in text,(text,err)
        assert export2.read_bytes()==export.read_bytes()
        empty=root/"Empty path";empty.mkdir()
        # The launcher relies on the system dirname on Unix. Test missing decoder via binary directly, not a fabricated decoder.
        proc=subprocess.run([str(bin),"start"],input=b"B\n1\nP\n3\nQ\n",env={**fresh,"PATH":str(empty)},capture_output=True,timeout=20)
        assert proc.returncode==0 and b"Action failed" in proc.stdout and b"ffprobe" in proc.stderr,(proc.stdout,proc.stderr)
        print("Keyboard launcher: fresh default profile, UTF-16 TSV + duplicate, safe CSV export/reimport in new process, dependency failure verified; real audio:",with_audio)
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
