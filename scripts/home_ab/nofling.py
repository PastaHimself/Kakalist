"""Shell test-APK driver and validation for the API35 emulator only; no motion injected into physical devices."""
import re
import time
from benchmark_android_library import bounds, wait_for
from profile_android_interaction import field, frame_summary
from benchmark_android_home import ROW, viewport

def anchor(nodes):
    view = viewport(nodes)
    if view is None:
        return None
    r,first,last = view
    marks=[]
    for n in nodes:
        if n.get("visible-to-user")=="false": continue
        if not ROW.search(" ".join(n.get(k,"") for k in ("text","content-desc"))): continue
        a=bounds(n)
        if a[3] <= r[1] or a[1] >= r[3] or a[2] <= r[0] or a[0] >= r[2]: continue
        for match in ROW.findall(" ".join(n.get(k,"") for k in ("text","content-desc"))):
            if first<=int(match)<=last: marks.append((int(match),a[1]-r[1],a[3]-r[1]))
    return (r,tuple(sorted(set(marks)))) if marks else None

def matching(a,b):
    if not a or not b or [x[0] for x in a]!=[x[0] for x in b]: return False
    return all(abs(x-y)<=8 for p,q in zip(a,b) for x,y in zip(p[1:],q[1:]))

def process_id(shell,pkg):
    pid=shell("pidof",pkg).strip()
    if not re.fullmatch(r"[1-9][0-9]*",pid): raise ValueError("Measured app process is missing or ambiguous")
    return pid

def restore_in_place(shell,pkg,pid,rect,marks,read):
    # This is NOT a measured gesture. Do not start another shell VM loading both app APKs.
    # A stock fast drag can fling here: accept only the verified original, settled viewport.
    x,y,xx,yy=rect
    for _ in range(4):
        shell("input","swipe",str((x+xx)//2),str(y+(yy-y)//4),str((x+xx)//2),str(y+3*(yy-y)//4),"140")
        time.sleep(.5)
        if process_id(shell,pkg)!=pid: raise ValueError("Measured app process changed during reset")
        if matching(read(),marks):
            time.sleep(.5)
            if matching(read(),marks) and process_id(shell,pkg)==pid: return
    raise ValueError("Failed to restore stable original pixel anchors in original process")

def measure(shell,pkg,calibrate=False):
    def installed_apk(package):
        apk=shell("pm","path",package).strip()
        if not re.fullmatch(r"package:/[a-zA-Z0-9_=/+.~-]+/base\.apk",apk):
            raise ValueError("Expected one installed base APK for each package")
        return apk[8:]
    # Android test APKs need not duplicate Kotlin stdlib from the target.
    # Load both dex paths in the external shell VM, never inside the measured process.
    classpath=installed_apk(pkg+".test")+":"+installed_apk(pkg)
    def start():
        shell("am","force-stop",pkg)
        launch=shell("am","start","-W","-n",pkg+"/com.metrolist.android.MainActivity","-a","android.intent.action.MAIN","-c","android.intent.category.LAUNCHER")
        if not re.search(r"^Status:\s*ok\s*$", launch,re.M): raise ValueError("Launcher failed")
        rect,marks=wait_for(shell,pkg,anchor)
        if marks[0][0]!=1: raise ValueError("Home not at fixture top")
        return field(launch,"TotalTime"),rect,marks
    ms,rect,marks=start()
    x,y,xx,yy=rect
    high,low=y+(yy-y)//4,y+3*(yy-y)//4
    def drive(mode,strokes=3):
        a,b=low,high
        out=shell("env","CLASSPATH="+classpath,"app_process","/system/bin","com.metrolist.android.perf.HomeTouchDriver",str((x+xx)//2),str(a),str(b),str(strokes),mode)
        m=re.fullmatch(r"HOME_TOUCH_OK strokes=(\d) max_late_ms=(\d+)",out.strip())
        if not m or int(m[1])!=strokes or int(m[2])>60: raise ValueError("External gesture driver did not complete on time")
        return int(m[2])
    def read():
        r,m=wait_for(shell,pkg,anchor)
        if r!=rect: raise ValueError("Viewport changed")
        return m
    if calibrate:
        ends={}
        for mode in ("hold","fling"):
            _,r,m=start()
            if r!=rect or not matching(m,marks): raise ValueError("Unmatched positive-control start")
            drive(mode,strokes=1)
            ends[mode]=read()
            time.sleep(.5)
            if mode=="hold" and not matching(ends[mode],read()): raise ValueError("Hold did not settle")
        # Expect a deliberately fast release to travel at least one additional fixture row.
        if ends["fling"][-1][0]<=ends["hold"][-1][0]: raise ValueError("Fling positive control not distinguishable")
        return {k:list(v) for k,v in ends.items()}
    def forward():
        shell("dumpsys","gfxinfo",pkg,"reset")
        late=drive("hold")
        stats=frame_summary(shell("dumpsys","gfxinfo",pkg),pkg)
        end=read()
        if end[0][0]<=marks[0][0] or end[-1][0]<=marks[-1][0] or stats["total_frames"]<10 or "p95_ms" not in stats:
            raise ValueError("No verified Home scroll/frame data")
        return dict(first=end[0][0],last=end[-1][0],anchors=end,max_input_late_ms=late,**stats)
    pid=process_id(shell,pkg)
    first=forward()
    restore_in_place(shell,pkg,pid,rect,marks,read)
    repeat=forward()
    if process_id(shell,pkg)!=pid: raise ValueError("Measured app process changed during sample")
    return dict(launch_total_ms=ms,start_rows=[marks[0][0],marks[-1][0]],start_anchors=marks,first_scroll=first,repeat_scroll=repeat)
