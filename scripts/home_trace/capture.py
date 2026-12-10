"""One diagnostic only: API 35, prepared synthetic offline candidate, no upload by this script."""
import argparse, json, pathlib, re, subprocess, sys, time, uuid
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from benchmark_android_home import viewport
from benchmark_android_library import disposable_runner, wait_for

PKG="com.metrolist.music.debug"
CFG="""
duration_ms: 10000
buffers { size_kb: 24576 fill_policy: RING_BUFFER }
data_sources { config { name: "linux.ftrace" ftrace_config {
  ftrace_events: "sched/sched_switch" ftrace_events: "sched/sched_waking"
  atrace_categories: "gfx" atrace_categories: "view" atrace_categories: "dalvik" atrace_categories: "input"
  atrace_apps: "com.metrolist.music.debug"
} } }
data_sources { config { name: "android.surfaceflinger.frametimeline" } }
data_sources { config { name: "linux.process_stats" process_stats_config { scan_all_processes_on_start: true } } }
"""
def capture(serial,folder):
    def cmd(*a,stdin=None):
        return subprocess.run(["adb","-s",serial,*a],input=stdin,text=True,capture_output=True,check=True,timeout=60).stdout
    def shell(*a): return cmd("shell",*a)
    sdk,_=disposable_runner(shell,PKG)
    if sdk!=35 or shell("settings","get","global","wifi_on").strip()!="0":
        raise ValueError("Only the fresh isolated offline API35 fixture is supported")
    shell("am","force-stop",PKG)
    status=shell("am","start","-W","-n",PKG+"/com.metrolist.android.MainActivity","-a","android.intent.action.MAIN","-c","android.intent.category.LAUNCHER")
    if not re.search(r"^Status:\s*ok\s*$",status,re.M): raise ValueError("Home did not launch")
    rect,first,last=wait_for(shell,PKG,viewport)
    if first!=1 or last>=96: raise ValueError("Expected top of signed-out synthetic Home")
    pid=shell("pidof",PKG).strip()
    if not re.fullmatch(r"[1-9]\d*",pid): raise ValueError("Expected one target process")
    x,y,xx,yy=rect
    guest="/data/misc/perfetto-traces/kakalist-"+uuid.uuid4().hex+".pftrace"
    # /proc/uptime uses guest boottime, Perfetto Android's default primary trace clock.
    def stamp(): return round(float(shell("cat","/proc/uptime").split()[0])*1e9)
    try:
        # --background-wait exits only after the tracing session has started.
        cmd("shell","perfetto","--background-wait","--txt","-c","-","-o",guest,stdin=CFG)
        t0=stamp()
        for _ in range(3):
            shell("input","swipe",str((x+xx)//2),str(y+(yy-y)*3//4),str((x+xx)//2),str(y+(yy-y)//4),"385")
            time.sleep(.35)
        t1=stamp()
        if t1-t0>8_500_000_000: raise ValueError("Gestures outlasted bounded recording window")
        time.sleep(10)  # close/flush the producer before pull
        r,f,l=wait_for(shell,PKG,viewport)
        if r!=rect or f<=first or l<=last or shell("pidof",PKG).strip()!=pid: raise ValueError("No verified same-process Home traversal")
        folder.mkdir(exist_ok=False)
        dest=folder/"candidate.pftrace"
        cmd("pull",guest,str(dest))
        if not 1024<=dest.stat().st_size<=40*1024*1024: raise ValueError("Incomplete/oversized capture")
        (folder/"window.json").write_text(json.dumps(dict(package=PKG,pid=int(pid),start_ns=t0,end_ns=t1,start_rows=[first,last],end_rows=[f,l],bytes=dest.stat().st_size,scope="debug offline API35 SwiftShader synthetic Home; single run"))+"\n")
    finally: shell("rm","-f",guest)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--serial",required=True)
    p.add_argument("--out",type=pathlib.Path,required=True)
    a=p.parse_args()
    capture(a.serial,a.out)
