"""Controlled HTTP range → real native audio output. Never contact a public host."""
import array, http.server, importlib.util, io, math, os, subprocess, sys, threading, time, wave
from pathlib import Path
root=Path(sys.argv[2]).resolve()
assert "xvfb-run" in os.environ["XAUTHORITY"] and os.environ["PULSE_SERVER"]=="unix:"+str(root/"server")
spec=importlib.util.spec_from_file_location("helper",Path(__file__).resolve().parents[2]/"player/scripts/smoke_x11.py")
h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
buf=io.BytesIO()
with wave.open(buf,"wb") as f:
    f.setparams((1,2,8000,0,"NONE",""));f.writeframes(b"".join(int(10000*math.sin(2*math.pi*(220 if i<32000 else 660)*i/8000)).to_bytes(2,"little",signed=True) for i in range(48000)))
wav=buf.getvalue()
seen=[];mode="ok"
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def do_GET(self):
        seen.append((self.path,self.headers.get("Range"),self.headers.get("Authorization"),self.headers.get("Cookie")))
        if mode=="redirect":
            self.send_response(302);self.send_header("Location","/forbidden");self.end_headers();return
        body=wav if mode!="bad" else bytes(len(wav))
        total=len(body) if mode!="oversize" else 2**24
        self.send_response(206);self.send_header("Content-Range",f"bytes 0-{len(body)-1}/{total}");self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)
srv=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
threading.Thread(target=srv.serve_forever,daemon=True).start()
binary=str(Path(sys.argv[1]).resolve())
p=subprocess.Popen([binary,"--fixture-audio",str(srv.server_port)])
try:
    w=h.until(lambda:h.call("xdotool","search","--onlyvisible","--pid",str(p.pid)).splitlines()[0]);h.call("xdotool","windowfocus","--sync",w)
    def title(v):h.until(lambda:v in h.call("xdotool","getwindowname",w))
    def key(v):h.call("xdotool","key","--clearmodifiers",v)
    cap=root/"capture.pcm"
    def frequency(hz):
        a=array.array("h");a.frombytes(cap.read_bytes()[-19200:]); 
        if sys.byteorder!="little":a.byteswap()
        return len(a)>9000 and max(a)>1500 and abs(sum(s<0<=t for s,t in zip(a,a[1:]))*48000/len(a)-hz)<20
    title("Ready; no request");time.sleep(.2);assert not seen
    key("F6");title("Playing.");h.until(lambda:frequency(220))
    key("F7");title("Seeked to 4 s");h.until(lambda:frequency(660));title("Finished (EOF)")
    for mode,why in [("redirect","Range fetch refused"),("oversize","Range fetch refused"),("bad","Rejected audio")]:
        before=len(seen);key("F6");h.until(lambda:len(seen)==before+1);title(why);assert seen[-1]==("/generated.wav","bytes=0-524287",None,None)
    assert seen==[("/generated.wav","bytes=0-524287",None,None)]*4,seen
    h.wm_close(w);assert p.wait(timeout=8)==0
    assert not list((root/"data").rglob("*.kkl"))
    print("Four explicit loopback Range requests, zero redirects followed. Independent PCM: 220 Hz before seek, 660 Hz after seek, EOF. Oversize and malformed responses rejected; no saved playlist.")
finally:
    if p.poll() is None:p.terminate();p.wait(timeout=8)
    srv.shutdown();srv.server_close()
