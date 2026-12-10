"""Download only on a disposable Windows CI runner. Nothing is installed or bundled with the application."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

# FFmpeg's download page identifies Gyan as a Windows builder. Microsoft's independent metadata:
# github.com/microsoft/winget-pkgs/blob/fc93865040a5d83afa54ef95563c306df4a5c69b/manifests/g/Gyan/FFmpeg/9.1/Gyan.FFmpeg.installer.yaml
URL="https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-full_build.zip"
SIZE=264268459
SHA="f9a83be8f97b8989a223a15e4af234accd0842bacf7c126af5a3aae759785e48"
def prepare():
    if os.name!='nt' or os.environ.get('GITHUB_ACTIONS')!='true': raise RuntimeError('disposable Windows CI only')
    dest=Path(tempfile.mkdtemp(prefix="kakalist-audio-",dir=os.environ['RUNNER_TEMP']))
    with tempfile.TemporaryDirectory(dir=dest) as t:
        archive=Path(t)/'tools.zip'
        subprocess.run(['curl.exe','-fsSL','--retry','1','--max-time','240','--max-filesize',str(SIZE),'--proto','=https','--proto-redir','=https',URL,'-o',str(archive)],check=True)
        with archive.open('rb') as f:
            if archive.stat().st_size!=SIZE or hashlib.file_digest(f,'sha256').hexdigest()!=SHA: raise ValueError('bad FFmpeg test dependency signature/digest')
        with zipfile.ZipFile(archive) as z:
            for exe in ['ffprobe.exe','ffplay.exe']:
                src=z.getinfo('ffmpeg-9.1-full_build/bin/'+exe)
                if not 0<src.file_size<=300*1024*1024: raise ValueError('invalid decoder size')
                with z.open(src) as a,(dest/exe).open('xb') as b:shutil.copyfileobj(a,b,length=1024*1024)
                version=subprocess.check_output([str(dest/exe),'-version'],encoding='utf-8',timeout=15)
                assert version.startswith(exe[:-4]+' version 9.1'),version[:100]
    with open(os.environ['GITHUB_PATH'],'a',encoding='utf-8') as f: print(dest,file=f)
if __name__=='__main__':prepare()
