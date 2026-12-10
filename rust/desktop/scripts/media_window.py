"""Real MPRIS client + actual desktop window on a disposable local bus and isolated audio device."""
import array,importlib.util,os,re,subprocess as sp,sys,time,wave
from pathlib import Path
spec=importlib.util.spec_from_file_location("h",Path(__file__).resolve().parents[2]/"player/scripts/smoke_x11.py")
h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
NAME="org.mpris.MediaPlayer2.KakalistOffline";IFACE="org.mpris.MediaPlayer2.Player";OBJ="/org/mpris/MediaPlayer2"
def main(binary,root):
    assert "xvfb-run" in os.environ["XAUTHORITY"] and os.environ["PULSE_SERVER"]=="unix:"+str(root/"server")
    assert os.environ["DBUS_SESSION_BUS_ADDRESS"].startswith("unix:")
    def g(dest,path,method,*args):return sp.check_output(["gdbus","call","--session","--dest",dest,"--object-path",path,"--method",method,"--",*args],text=True,stderr=sp.DEVNULL).strip()
    def owner():return "true" in g("org.freedesktop.DBus","/org/freedesktop/DBus","org.freedesktop.DBus.NameHasOwner",NAME)
    def prop(n):return g(NAME,OBJ,"org.freedesktop.DBus.Properties.Get",IFACE,n)
    def op(method,*args):return g(NAME,OBJ,IFACE+"."+method,*args)
    def track():return re.search("objectpath '([^']+)'",prop("Metadata")).group(1)
    def pos():return int(re.search(r"int64 (-?\d+)",prop("Position")).group(1))
    def key(*args):h.call("xdotool","key","--clearmodifiers",*args)
    def wait_status(v):h.until(lambda:v in prop("PlaybackStatus"))
    cap=root/"capture.pcm"
    def loud(off):
        a=array.array("h");b=cap.read_bytes()[off:];a.frombytes(b[:len(b)//2*2])
        if sys.byteorder!="little":a.byteswap()
        return sum(abs(x)>250 for x in a)
    wav=root/"private-song.wav"
    with wave.open(str(wav),"wb") as f:
        f.setparams((1,2,8000,0,"NONE",""));f.writeframes((b"\x00\x29"*8+b"\x00\xd7"*8)*9000)
    playlist=root/"secret-project.m3u";playlist.write_text(f"{wav.name}\n"*3)
    assert not owner()
    p=sp.Popen([binary])
    try:
        w=h.until(lambda:h.call("xdotool","search","--onlyvisible","--pid",str(p.pid)).splitlines()[0]);h.call("xdotool","windowfocus","--sync",w)
        def title(v):return h.until(lambda:v in h.call("xdotool","getwindowname",w))
        title("No account");assert not owner();key("F10");h.until(owner);wait_status("Stopped")
        op("Play");time.sleep(.18);wait_status("Stopped")
        try:op("OpenUri","https://invalid.example/unopened")
        except sp.CalledProcessError:pass
        else:raise AssertionError("accepted external URI")
        key("F2");time.sleep(.2);h.call("xdotool","type","--clearmodifiers",str(playlist));key("Return");title("Imported 3")
        key("Return");wait_status("Playing");first=track();off=cap.stat().st_size;h.until(lambda:loud(off)>3000)
        assert "private-song" not in prop("Metadata") and str(root) not in prop("Metadata")
        op("Next");h.until(lambda:track()!=first and "Playing" in prop("PlaybackStatus"));second=track();op("Pause");wait_status("Paused")
        title("Track 2/3 | Paused");time.sleep(.3);off=cap.stat().st_size;time.sleep(.2);assert loud(off)==0
        op("SetPosition",first,"7000000");time.sleep(.35);assert pos()<4_000_000
        op("SetPosition",second,"5000000");h.until(lambda:abs(pos()-5_000_000)<200_000)
        op("Seek","-1000000");h.until(lambda:abs(pos()-4_000_000)<200_000)
        op("PlayPause");wait_status("Playing");off=cap.stat().st_size;h.until(lambda:loud(off)>3000)
        op("Previous");title("Track 1/3 | Playing");op("Stop");wait_status("Stopped")
        key("F10");h.until(lambda:not owner());key("F10");h.until(owner)
        h.wm_close(w);assert p.wait(timeout=10)==0;h.until(lambda:not owner())
        print("Actual external gdbus client: visit opt-in/no remote startup, duplicate identity, next/previous, pause, stale/valid seek, audio, stop, revoke and name cleanup.",flush=True)
    finally:
        if p.poll() is None:p.terminate();p.wait(timeout=5)
if __name__=="__main__":main(str(Path(sys.argv[1]).resolve()),Path(sys.argv[2]).resolve())
