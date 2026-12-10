"""Drive the actual native desktop app in a disposable X11 + private audio session; no test API in the product."""
import csv,array,importlib.util,os,re,struct,subprocess as sp,sys,time,wave
from pathlib import Path
spec=importlib.util.spec_from_file_location("xhelper",Path(__file__).resolve().parents[2]/"player/scripts/smoke_x11.py")
helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def main(binary,root):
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
    def start():
        p=sp.Popen([binary],stdout=sp.DEVNULL,stderr=sys.stderr)
        try:w=helper.until(lambda:helper.call("xdotool","search","--onlyvisible","--pid",str(p.pid)).splitlines()[0])
        except BaseException:p.terminate();p.wait(timeout=5);raise
        helper.call("xdotool","windowfocus","--sync",w);return p,w
    def title(w):return helper.call("xdotool","getwindowname",w)
    def wait(w,s):
        try:return helper.until(lambda:s in title(w) and title(w))
        except AssertionError:raise AssertionError((s,title(w)))
    def key(*k):helper.call("xdotool","key","--clearmodifiers",*k)
    p,w=start()
    try:
        wait(w,"No account");key("F2");time.sleep(.15);helper.call("xdotool","type","--clearmodifiers","--delay","6",str(play));key("Return")
        wait(w,"Imported 3 tracks");key("Down","Down","Return");wait(w,"Track 3/3 | Playing")
        first=capture.stat().st_size;helper.until(lambda:loud(first)>5000)
        key("space");wait(w,"Track 3/3 | Paused");key("Right");time.sleep(.6)
        saved=int(re.search(r"Paused \| (\d+) ms",title(w)).group(1));assert saved>=2000,saved
        helper.wm_close(w);assert p.wait(timeout=8)==0;play.unlink()
        p,w=start();wait(w,"No account");key("r");seen=wait(w,"Track 3/3 | Paused");actual=int(re.search(r"Paused \| (\d+) ms",seen).group(1));assert abs(saved-actual)<150,(saved,actual)
        time.sleep(.4);silent=capture.stat().st_size;time.sleep(.25);assert loud(silent)==0,"unexpected autoplay"
        after=capture.stat().st_size;key("space");wait(w,"Track 3/3 | Playing");helper.until(lambda:loud(after)>5000)
        print(f"Real Rust GUI twice: third duplicate, pause/seek at {saved} ms, restored paused at {actual} ms; second output {loud(after)} non-silent samples.",flush=True)
        helper.wm_close(w);assert p.wait(timeout=8)==0
        # Third-party table: deliberately map the same column twice, then fix it through the real form.
        unicode_audio=src/"音楽 Café.wav";unicode_audio.write_bytes((src/"a.wav").read_bytes())
        sheet=src/"mapped.tsv";rows=[
            ["title","album","path","artist","private notes"],
            ["=first","Album 1",unicode_audio.name,"芸術家","DO_NOT_SAVE"],
            ["middle\r\nrow","Album 2","b.wav","Other","DO_NOT_SAVE"],
            ['"third", same sound',"Album 3",unicode_audio.name,"芸術家","DO_NOT_SAVE"]]
        with sheet.open("w",encoding="utf-16",newline="") as f:csv.writer(f,delimiter="\t").writerows(rows)
        p,w=start();wait(w,"No account")
        def typein(t):helper.call("xdotool","type","--clearmodifiers","--delay","6",str(t))
        def mapping():key("F2");time.sleep(.15);typein(sheet);key("Return");wait(w,"Map columns")
        count=lambda:len(list((Path(os.environ["XDG_DATA_HOME"])/"kakalist-rust").glob("*.kkl")))
        before=count();mapping();key("Escape");wait(w,"Import cancelled");assert count()==before
        # Import field retains the user's previous path after cancel. Explicitly replace rather than append.
        key("F2");time.sleep(.1);key("ctrl+a");typein(sheet);key("Return");wait(w,"Map columns")
        key("F3");time.sleep(.1);key("ctrl+a");typein("3 3 4 2");key("ctrl+Return");wait(w,"Use different columns");assert count()==before
        key("F3");time.sleep(.1);key("ctrl+a");typein("3 1 4 2");key("ctrl+Return");wait(w,"Imported 3 tracks");assert count()==before+1
        dest=src/"safe-export.csv";key("F4");wait(w,"New CSV destination");time.sleep(.15);typein(dest);key("Return");wait(w,"Exported safe CSV")
        with dest.open(encoding="utf8",newline="") as f:data=list(csv.reader(f))
        assert data[1:]==[["text:"+r[2],"text:"+r[0],"text:"+r[3],"text:"+r[1]] for r in rows[1:]] and "DO_NOT_SAVE" not in dest.read_text()
        sheet.unlink();key("F6");wait(w,"Archived selected");key("F7");wait(w,"1 archived playlists");key("F6");wait(w,"Restored selected");key("F7");wait(w,"2 saved playlists")
        # Reimport the exported safe CSV, explicitly confirm the proposed mapped columns, then select the third occurrence.
        key("F2");time.sleep(.15);typein(dest);key("Return");wait(w,"Map columns");key("ctrl+Return");wait(w,"Imported 3 tracks")
        key("Down","Down","Return");wait(w,"Track 3/3 | Playing");off=capture.stat().st_size;helper.until(lambda:loud(off)>5000)
        key("s");wait(w,"Stopped; listening position saved");helper.wm_close(w);assert p.wait(timeout=8)==0
        print("Native GUI: cancelled and wrong mappings made no writes; Unicode media path, UTF-16, duplicate #3, safe export/reimport, archive/restore and real audio passed.",flush=True)
    finally:
        if p.poll() is None:p.terminate();p.wait(timeout=5)
if __name__=="__main__":main(str(Path(sys.argv[1]).resolve()),Path(sys.argv[2]).resolve())
