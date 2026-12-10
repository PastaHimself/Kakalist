"""Exercise an old fork binary, an unpacked candidate and the old binary again against the same disposable profile."""
import array,importlib.util,os,re,struct,subprocess as sp,sys,time,wave
from pathlib import Path
spec=importlib.util.spec_from_file_location("xhelper",Path(__file__).resolve().parents[2]/"player/scripts/smoke_x11.py")
helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def main(binary,root,old):
    pids=[]; legacy=root/"synthetic-room-marker";legacy.write_bytes(b"untouched")
    assert "xvfb-run" in os.environ.get("XAUTHORITY","") and os.environ["PULSE_SERVER"]=="unix:"+str(root/"server")
    src=root/"Private music";src.mkdir()
    for n,step in [("a",16),("b",32)]:
        with wave.open(str(src/(n+".wav")),"wb") as w:
            w.setparams((1,2,8000,0,"NONE",""));w.writeframes(b"".join(struct.pack("<h",6000 if i%step<step//2 else -6000) for i in range(8000*16)))
    play=src/"inputs.m3u";play.write_text("#EXTM3U\na.wav\nb.wav\na.wav\n")
    capture=root/"capture.pcm"
    def loud(offset):
        b=capture.read_bytes()[offset:];a=array.array("h");a.frombytes(b[:len(b)//2*2])
        if sys.byteorder!="little":a.byteswap()
        return sum(abs(v)>100 for v in a)
    def start(app):
        p=sp.Popen([app],stdout=sp.DEVNULL,stderr=sys.stderr)
        try:w=helper.until(lambda:helper.call("xdotool","search","--onlyvisible","--pid",str(p.pid)).splitlines()[0])
        except BaseException:p.terminate();p.wait(timeout=5);raise
        helper.call("xdotool","windowfocus","--sync",w);pids.append(p.pid);return p,w
    def title(w):return helper.call("xdotool","getwindowname",w)
    def wait(w,s):
        try:return helper.until(lambda:s in title(w) and title(w))
        except AssertionError:raise AssertionError((s,title(w)))
    def key(*k):helper.call("xdotool","key","--clearmodifiers",*k)
    p,w=start(old)
    try:
        wait(w,"No account");key("F2");time.sleep(.15);helper.call("xdotool","type","--clearmodifiers","--delay","6",str(play));key("Return")
        wait(w,"Imported 3 tracks");key("Down","Down","Return");wait(w,"Track 3/3 | Playing")
        first=capture.stat().st_size;helper.until(lambda:loud(first)>5000)
        key("space");wait(w,"Track 3/3 | Paused");key("Right");time.sleep(.6)
        saved=int(re.search(r"Paused \| (\d+) ms",title(w)).group(1));assert saved>=2000,saved
        helper.wm_close(w);assert p.wait(timeout=8)==0;play.unlink()
        files=list((root/"data/kakalist-rust").glob("*.kkl"));assert len(files)==1; original=files[0].read_bytes()
        p,w=start(binary);wait(w,"No account");key("r");seen=wait(w,"Track 3/3 | Paused");actual=int(re.search(r"Paused \| (\d+) ms",seen).group(1));assert abs(saved-actual)<150,(saved,actual)
        time.sleep(.4);silent=capture.stat().st_size;time.sleep(.25);assert loud(silent)==0,"unexpected autoplay"
        after=capture.stat().st_size;key("space");wait(w,"Track 3/3 | Playing");helper.until(lambda:loud(after)>5000)
        key("space");wait(w,"Track 3/3 | Paused");key("Right");time.sleep(.5)
        newer=int(re.search(r"Paused \| (\d+) ms",title(w)).group(1));assert newer>=actual+1800
        helper.wm_close(w);assert p.wait(timeout=8)==0
        p,w=start(old);wait(w,"No account");key("r");state=wait(w,"Track 3/3 | Paused")
        rolled=int(re.search(r"Paused \| (\d+) ms",state).group(1));assert rolled==newer,(rolled,newer)
        time.sleep(.4);off=capture.stat().st_size;time.sleep(.25);assert loud(off)==0
        off=capture.stat().st_size;key("space");wait(w,"Track 3/3 | Playing");helper.until(lambda:loud(off)>5000)
        helper.wm_close(w);assert p.wait(timeout=8)==0
        assert files[0].read_bytes()==original and legacy.read_bytes()==b"untouched" and len(set(pids))==3 and saved==actual
        print(f"Actual old -> unpacked candidate -> old: duplicate #3, exact paused positions {saved}/{newer}ms, independent audio, immutable old snapshot.",flush=True)
    finally:
        if p.poll() is None:p.terminate();p.wait(timeout=5)
if __name__=="__main__":main(str(Path(sys.argv[1]).resolve()),Path(sys.argv[2]).resolve(),str(Path(sys.argv[3]).resolve()))
