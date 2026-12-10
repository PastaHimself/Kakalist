"""Fresh hosted AVD only. Verify preparation and real Home rows, not timing."""
import os, pathlib, sys
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from benchmark_android_library import tap, wait_for
from editorial_view import frame
from profile_android_interaction import adb
from verify import PKG
def smoke():
    assert os.environ.get("GITHUB_ACTIONS")=="true"
    s=lambda *a: adb("emulator-5554",*a)
    assert s("getprop","ro.boot.qemu").strip()=="1" or s("getprop","ro.kernel.qemu").strip()=="1"
    assert s("getprop","ro.build.version.sdk").strip()=="35"
    assert s("settings","get","global","airplane_mode_on").strip()=="1"
    assert s("settings","get","global","wifi_on").strip()=="0"
    s("am","start","-W","-n",PKG+"/com.metrolist.android.perf.HomeFixtureActivity")
    tap(s,PKG,"Prepare 96 synthetic Home tracks in the isolated benchmark app")
    wait_for(s,PKG,lambda ns: next((True for n in ns if n.get("text","").startswith("Ready.")),None))
    s("am","force-stop",PKG)
    s("am","start","-W","-n",PKG+"/com.metrolist.android.MainActivity","-a","android.intent.action.MAIN","-c","android.intent.category.LAUNCHER")
    def shown(nodes, label):
        return True if any(n.get(k)==label for n in nodes for k in ("text","content-desc")) else None
    wait_for(s,PKG,lambda ns: shown(ns,"Kakalist"))
    rect,_=wait_for(s,PKG,frame)
    x,y,xx,yy=rect
    def advance():
        s("input","swipe",str((x+xx)//2),str(y+(yy-y)*7//10),str((x+xx)//2),str(y+(yy-y)*5//10),"400")
    from benchmark_android_library import nodes, tree
    saw_spotlight=False
    start=None
    for attempt in range(10):
        ns=nodes(tree(s),PKG)
        saw_spotlight |= shown(ns,"Spotlight") is True
        current=frame(ns)
        if current and current[0]==rect and current[1]:
            rows=current[1]
            if start is None and 1 in rows:
                start=(min(rows),max(rows))
            if start and saw_spotlight and min(rows)>start[0] and max(rows)>start[1]:
                print(f"OFFLINE_RELEASE_LIKE_HOME_OK masthead+Spotlight; vertical rows {start} -> {(min(rows),max(rows))}; synthetic, no frame measurement")
                return
        if attempt<9: advance()
    raise ValueError(f"No verified editorial vertical traversal: spotlight={saw_spotlight}, initial={start}")
if __name__=="__main__": smoke()
