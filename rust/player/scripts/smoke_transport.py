#!/usr/bin/env python3
"""Real X11 user controls, real local mpv decode/output clock, no user profile, audio or network."""
import array, math, os, signal, pathlib, re, shutil, subprocess as sp, sys, tempfile, time, wave
from smoke_x11 import call, until, live, wm_close
P=pathlib.Path
def wav(path,rate,seconds,hz):
    pcm=array.array('h',(int(6000*math.sin(2*math.pi*hz*n/rate)) for n in range(int(rate*seconds))))
    if sys.byteorder!='little': pcm.byteswap()
    with wave.open(str(path),'wb') as w:w.setparams((1,2,rate,0,'NONE',''));w.writeframes(pcm)
def main(exe):
    assert 'xvfb-run' in os.environ.get('XAUTHORITY',''),"isolated Xvfb display required"
    real=shutil.which('mpv');assert real,"real mpv required"
    with tempfile.TemporaryDirectory(prefix='kk-window-audio-') as folder:
        root=P(folder);private=root/'private';private.mkdir(mode=0o700);wr=root/'bin';wr.mkdir()
        wrapper=wr/'mpv';wrapper.write_text('#!/bin/sh\nexec "$KK_TEST_REAL_MPV" --ao=null "$@"\n');wrapper.chmod(0o700)
        wav(root/'a.wav',8000,7,261);wav(root/'b.wav',16000,1.25,523);wav(root/'c.wav',11025,1.25,392)
        src=root/'q.m3u';src.write_text('#EXTM3U\na.wav\na.wav\nb.wav\nc.wav\nmissing.wav\nhttps://invalid.example/not-loaded.wav\n')
        env=dict(os.environ,HOME=str(root),TMPDIR=str(private),KAKALIST_LIBRARY_DIR=str(root/'lib'),KAKALIST_NATIVE_TRANSPORT='1',KK_TEST_REAL_MPV=real,PATH=str(wr)+':'+os.environ['PATH'])
        p=sp.Popen([exe,'--import',str(src)],env=env);seen=set()
        def descendants(pid):
            out=set()
            for f in P("/proc",str(pid),"task").glob("*/children"):
                try:out.update(f.read_text().split())
                except FileNotFoundError:pass
            return out.union(*(descendants(k) for k in tuple(out)))
        def children():
            kids=[]
            for pid in descendants(p.pid):
                try:
                    if P('/proc',str(pid),'comm').read_text().strip()=='mpv':kids.append(pid)
                except FileNotFoundError:pass
            seen.update(kids);return kids
        try:
            win=until(lambda:call('xdotool','search','--onlyvisible','--pid',str(p.pid)).splitlines()[0]);call('xdotool','windowfocus','--sync',win)
            key=lambda k:call('xdotool','key',k)
            title=lambda:call('xdotool','getwindowname',win)
            def status(label,idx,lower=-1,upper=100000,rate=8000):
                def sample():
                    text=title();m=re.search(r'(Playing|Paused|Seeking) (\d+)/6: (\d+) / (\d+) ms; (\d+) Hz',text)
                    if m and m[1]==label and int(m[2])==idx and lower<=int(m[3])<=upper and int(m[5])==rate:
                        children();return(int(m[3]),int(m[4]))
                    return None
                return until(sample)
            key('Return');at,d=status('Playing',1,200);assert 6900<=d<=7100
            key('space');paused,_=status('Paused',1);time.sleep(.45);stationary,_=status('Paused',1);assert abs(stationary-paused)<=70,(stationary,paused)
            key('l');forward,_=status('Paused',1,paused+1600,paused+2350);key('j');back,_=status('Paused',1,max(0,forward-2400),forward-1550)
            key('space');status('Playing',1,back+180)
            old=set(children());key('n');status('Playing',2,0,1800);until(lambda:all(not live(c) for c in old))
            key('p');status('Playing',1,0,1800)
            key('n');status('Playing',2,0,1800);key('n');status('Playing',3,0,1200,16000)
            status('Playing',4,0,1100,11025) # no control command: natural EOF advanced to the next real track
            until(lambda:'Playback finished with 2 errors' in title());until(lambda:not children())
            key('Return');status('Playing',1,0,1500);key('Escape');until(lambda:'Stopped' in title());until(lambda:not children())
            key('Return');status('Playing',1,0,1500);old=children();assert len(old)==1;os.kill(int(old[0]),signal.SIGKILL)
            status('Playing',2,0,1600);assert children();wm_close(win);assert p.wait(timeout=5)==0
            until(lambda:all(not live(c) for c in seen));assert not list(private.iterdir()),'private IPC directories leaked'
        except Exception:
            if 'win' in locals(): print('Last real GUI state:',title(),file=sys.stderr)
            raise
        finally:
            if p.poll() is None:
                if 'win' in locals():wm_close(win)
                else:p.terminate()
                p.wait(timeout=6)
    print('PASS real native UI/audio: 8/16/11.025 kHz decode, confirmed position, pause, exact seek both ways, resume, duplicate next/previous, EOF, errors, stop, WM close and IPC/child cleanup')
if __name__=='__main__':main(sys.argv[1])
