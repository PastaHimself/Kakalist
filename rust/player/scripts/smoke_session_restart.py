"""Three real native player processes, one private library, synthetic local audio."""
import os,pathlib,re,shutil,subprocess as sp,sys,tempfile,time
from smoke_transport import wav
from smoke_x11 import call,until,wm_close
P=pathlib.Path
def main(exe):
    assert 'xvfb-run' in os.environ.get('XAUTHORITY','')
    real=shutil.which('mpv'); assert real
    with tempfile.TemporaryDirectory(prefix='kk-durable-') as temp:
        root=P(temp); profile=root/'profile'; ipc=root/'ipc';ipc.mkdir(mode=0o700)
        wrapper=root/'mpv';wrapper.write_text('#!/bin/sh\nexec "$KK_REAL_MPV" --ao=null "$@"\n');wrapper.chmod(0o700)
        wav(root/'a.wav',8000,16,220);wav(root/'b.wav',16000,16,330)
        src=root/'q.m3u';src.write_text('a.wav\nb.wav\na.wav\n')
        env=dict(os.environ,HOME=temp,TMPDIR=str(ipc),KAKALIST_LIBRARY_DIR=str(profile),KK_REAL_MPV=real,PATH=temp+':'+os.environ['PATH'])
        env.pop('KAKALIST_NATIVE_TRANSPORT',None)
        def launch(*args):
            p=sp.Popen([exe,*args],env=env);w=until(lambda:call('xdotool','search','--onlyvisible','--pid',str(p.pid)).splitlines()[0]);call('xdotool','windowfocus','--sync',w);return p,w
        key=lambda k: call('xdotool','key',k)
        def title():return call('xdotool','getwindowname',w)
        def status(label,lo,hi):
            def sample():
                m=re.search(label+r' 3/3: (\d+) / (\d+) ms; 8000 Hz',title())
                if m and lo<=int(m[1])<=hi and 15800<=int(m[2])<=16200:return int(m[1])
            return until(sample)
        def close():
            wm_close(w);assert p.wait(timeout=8)==0;until(lambda:not list(ipc.iterdir()))
        p=None
        try:
            p,w=launch('--import',str(src));key('Down');key('Down');key('Return');status('Playing',900,6000)
            key('space');pos=status('Paused',800,6500);key('l');saved=status('Paused',pos+1600,pos+2400);close()
            checkpoint=profile/'player-session-v1';assert checkpoint.stat().st_mode&0o777==0o600
            src.unlink();p,w=launch();time.sleep(.35);assert not list(ipc.iterdir()) and 'Playing' not in title()
            key('r');before=status('Paused',saved-400,saved+400);time.sleep(.4);assert abs(status('Paused',saved-400,saved+400)-before)<80
            key('space');status('Playing',before+200,before+1800);close()
            intact=checkpoint.read_bytes();(root/'a.wav').unlink();p,w=launch();key('r');until(lambda:'saved track unavailable' in title());assert not list(ipc.iterdir());close();assert intact==checkpoint.read_bytes()
        finally:
            if p is not None and p.poll() is None:
                print('Last window state:',title(),file=sys.stderr);close()
    print('PASS native process restart: third duplicate restored with actual decoder position and pause; explicit resume, no autoplay, missing-media refusal and private IPC cleanup')
if __name__=='__main__':main(sys.argv[1])
