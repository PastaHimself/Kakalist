"""Fresh hosted AVD only. Verify preparation and real Home rows, not timing."""
import os, pathlib, sys
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from benchmark_android_library import tap, wait_for
from benchmark_android_home import viewport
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
    rect,first,last=wait_for(s,PKG,viewport)
    assert first==1 and last<96
    x,y,xx,yy=rect
    s("input","swipe",str((x+xx)//2),str(y+(yy-y)*3//4),str((x+xx)//2),str(y+(yy-y)//4),"385")
    def progressed(ns):
        v=viewport(ns)
        return v if v and v[0]==rect and v[1]>first and v[2]>last else None
    _,a,b=wait_for(s,PKG,progressed)
    print(f"OFFLINE_RELEASE_LIKE_HOME_OK {first}:{last} -> {a}:{b}; synthetic, no frame measurement")
if __name__=="__main__": smoke()
