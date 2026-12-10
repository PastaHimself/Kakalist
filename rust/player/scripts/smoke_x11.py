"""Launch via xvfb-run: verify real X11 input, restart, audio children and orderly window close."""
import ctypes as C
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time
import wave

def call(*args):
    return sp.check_output(args, text=True, stderr=sp.DEVNULL).strip()

def until(test):
    limit = time.monotonic() + 10
    while time.monotonic() < limit:
        try:
            out = test()
            if out:
                return out
        except (sp.CalledProcessError, FileNotFoundError, ProcessLookupError):
            pass
        time.sleep(.05)
    raise AssertionError(f"timed out: {test}")

def live(pid):
    try:
        return Path(f"/proc/{pid}/stat").read_text().split(") ", 1)[1][0] not in "ZX"
    except FileNotFoundError:
        return False

def descendants(pid):
    out = []
    try:
        for c in Path(f"/proc/{pid}/task/{pid}/children").read_text().split():
            out.extend([c, *descendants(c)])
    except FileNotFoundError:
        pass
    return out

def wm_close(w):
    # xdotool windowclose destroys the window; instead send the ICCCM graceful-close event.
    x = C.CDLL("libX11.so.6")
    x.XOpenDisplay.argtypes = [C.c_char_p]
    x.XOpenDisplay.restype = C.c_void_p
    x.XInternAtom.argtypes = [C.c_void_p, C.c_char_p, C.c_int]
    x.XInternAtom.restype = C.c_ulong
    x.XSendEvent.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_long, C.c_void_p]
    x.XSync.argtypes = [C.c_void_p, C.c_int]
    x.XCloseDisplay.argtypes = [C.c_void_p]
    d = x.XOpenDisplay(None)
    assert d
    class Message(C.Structure):
        _fields_ = [("type", C.c_int), ("serial", C.c_ulong), ("sent", C.c_int), ("display", C.c_void_p), ("window", C.c_ulong), ("atom", C.c_ulong), ("format", C.c_int), ("data", C.c_long * 5)]
    storage = (C.c_long * 24)()
    m = Message.from_buffer(storage)
    m.type, m.display, m.window, m.format = 33, d, int(w), 32
    m.atom = x.XInternAtom(d, b"WM_PROTOCOLS", 0)
    m.data[0] = x.XInternAtom(d, b"WM_DELETE_WINDOW", 0)
    assert x.XSendEvent(d, int(w), 0, 0, C.byref(storage))
    x.XSync(d, 0)
    x.XCloseDisplay(d)

def main(ui):
    # Refuse to operate on a normal user display (including VNC).
    if "xvfb-run" not in os.environ.get("XAUTHORITY", ""):
        raise RuntimeError("run via xvfb-run -a, never on an existing graphical session")
    with tempfile.TemporaryDirectory(prefix="kakalist-window-") as tmp:
        t = Path(tmp)
        env = dict(os.environ,KAKALIST_NATIVE_TRANSPORT="0", KAKALIST_LIBRARY_DIR=str(t/"library"), SDL_AUDIODRIVER="dummy")
        source = t/"input.m3u"
        with wave.open(str(t/"sound.wav"), "wb") as f:
            f.setparams((1, 2, 8000, 0, "NONE", "not compressed"))
            f.writeframes(b"\0\0"*8000*20)
        source.write_text("#EXTM3U\n#EXTINF:20,One\nsound.wav\n#EXTINF:20,Two\nsound.wav\n")
        def launch():
            p = sp.Popen([ui], env=env)
            win = until(lambda: call("xdotool","search","--onlyvisible","--pid",str(p.pid)).splitlines()[0])
            call("xdotool","windowfocus","--sync",win)
            return p,win
        def gui_import(w):
            call("xdotool","key","i")
            call("xdotool","type","--clearmodifiers","--delay","4",str(source))
            call("xdotool","key","Return")
        def name(w,phrase):
            return until(lambda: phrase in call("xdotool","getwindowname",w))
        p,w=launch()
        try:
            gui_import(w);name(w,"Imported input (2 tracks)")
            gui_import(w);name(w,"Updated input (2 tracks)")
            assert len(list((t/"library").glob("*.kkl")))==1
            wm_close(w);assert p.wait(timeout=5)==0
            source.unlink()
            p,w=launch()
            dest=t/"roundtrip.csv"
            call("xdotool","key","e");call("xdotool","type","--clearmodifiers",str(dest));call("xdotool","key","Return")
            name(w,"Saved safe CSV");assert "text:One" in dest.read_text()
            call("xdotool","key","i");call("xdotool","type","--clearmodifiers",str(dest));call("xdotool","key","Return")
            name(w,"Imported roundtrip (2 tracks)");assert len(list((t/"library").glob("*.kkl")))==2
            wm_close(w);assert p.wait(timeout=5)==0
            p,w=launch()
            call("xdotool","key","Down","Return")
            name(w,"Playing 2:")
            player=lambda: [c for c in descendants(p.pid) if Path(f"/proc/{c}/comm").read_text().strip()=="ffplay"]
            kids=until(player)
            call("xdotool","key","Escape");name(w,"Stopped")
            until(lambda: all(not live(k) for k in kids))
            call("xdotool","key","Return")
            kids=until(player)
            wm_close(w);assert p.wait(timeout=5)==0
            until(lambda: all(not live(k) for k in kids))
        finally:
            if p.poll() is None:
                wm_close(w)
                p.wait(timeout=5)
    print("PASS: native window import, re-import, restart without source, track selection, real audio, stop and WM close")
if __name__=="__main__":
    main(sys.argv[1])
