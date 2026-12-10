"""Two fresh, non-privileged callers; no access to any real account or media."""
import ctypes as C
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import wave

def run(phase, lib, d):
    lib = C.CDLL(lib)
    call = lib.kakalist_offline_session_v1
    call.argtypes = [C.c_char_p, C.c_size_t, C.c_void_p, C.c_size_t, C.POINTER(C.c_size_t)]
    call.restype = C.c_uint32
    def msg(s, cap=8192, expect=0):
        q = s.encode("ascii"); buf = C.create_string_buffer(8192); n = C.c_size_t(999)
        assert call(q,len(q),buf,cap,C.byref(n)) == expect
        assert (n.value > 0 if not expect else n.value == 0)
        return buf.raw[:n.value].decode("ascii")
    cmd = "start\n%s\n2\n%s.m3u"%(d,"a"*32) if phase=="save" else "restore\n%s\n\n"%d
    msg(cmd, 8191, 2)
    reply = msg(cmd).splitlines(); _,h,idx,n,g,pos,dur,paused,_ = reply[0].split()
    assert idx=="2" and n=="3" and len(set(reply[1:]))==1
    if phase=="save":
        assert pos=="0" and dur=="0"
        msg("open\n%s\n%s\n12000\n"%(h,g))
        msg("sample\n%s\n%s\n3000\n1"%(h,g))
    else: assert (pos,dur,paused)==("3000","12000","1")
    msg("close\n"+h); msg("close\n"+h,expect=3)
if __name__=="__main__":
    if len(sys.argv)==4: run(*sys.argv[1:])
    else:
        with tempfile.TemporaryDirectory() as t:
            root=Path(t).resolve()/"kakalist-offline-v1"; root.mkdir(mode=0o700)
            media=root/"media";media.mkdir(mode=0o700); f=media/"temp.wav"
            with wave.open(str(f),"wb") as w:
                w.setparams((1,2,8000,0,"NONE","not compressed"));w.writeframes(b"\0\0"*8000)
            name=hashlib.sha256(f.read_bytes()).hexdigest()+".wav"; f.rename(media/name)
            (media/("a"*32+".m3u")).write_text((name+"\n")*3)
            for phase in ["save","restore"]:subprocess.run([sys.executable,__file__,phase,sys.argv[1],str(root)],check=True)
            print("Two C ABI processes restored exact paused duplicate 3 at 3000 ms; short buffer and stale handle refused.")
