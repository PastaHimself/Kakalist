"""Debug, generated Home data only. Compare one APK pair on this workflow's disposable AVD."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from benchmark_android_home import FIXTURE, METHOD
from benchmark_android_library import bounds, disposable_runner, fixture_passed, wait_for
from home_ab.nofling import anchor, matching, measure, process_id, restore_in_place
from profile_android_interaction import field, frame_summary

PKG = "com.metrolist.music.debug"
SOURCE = "1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2"
CANDIDATE = "ae2f0812d1975a34d04f2b734352b0cb2a6c0efe"
DURATION = 24
LIMIT = 36 * 1024 * 1024
CONFIG = """
duration_ms: %d
buffers { size_kb: 16384 fill_policy: RING_BUFFER }
write_into_file: true
file_write_period_ms: 1000
flush_period_ms: 2000
max_file_size_bytes: %d
data_sources { config { name: "linux.ftrace" ftrace_config {
  ftrace_events: "sched/sched_switch" ftrace_events: "sched/sched_waking"
  atrace_categories: "gfx" atrace_categories: "view" atrace_categories: "dalvik" atrace_categories: "input"
  atrace_apps: "com.metrolist.music.debug"
} } }
data_sources { config { name: "android.surfaceflinger.frametimeline" } }
data_sources { config { name: "linux.process_stats" process_stats_config { scan_all_processes_on_start: true } } }
""" % (DURATION * 1000, LIMIT)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def adb(*args, stdin=None):
    return subprocess.run(["adb", "-s", "emulator-5554", *args], input=stdin, check=True,
                          capture_output=True, text=True, timeout=100).stdout


def shell(*args):
    return adb("shell", *args)


def offline_runner():
    sdk, runner = disposable_runner(shell, PKG)
    if sdk != 35 or shell("settings", "get", "global", "wifi_on").strip() != "0":
        raise ValueError("Requires offline disposable API35 emulator")
    return runner


def seed(n):
    runner = offline_runner()
    if shell("pm", "clear", PKG).strip() != "Success":
        raise ValueError("Fresh synthetic app profile required")
    for method in (METHOD, "verifySeedSurvivesFreshProcess"):
        shell("am", "force-stop", PKG)
        transcript = shell("am", "instrument", "-w", "-r", "-e", "syntheticPerf", "1",
                           "-e", "syntheticChipCount", str(n), "-e", "class", f"{FIXTURE}#{method}", runner)
        fixture_passed(transcript, FIXTURE, method)


def now():
    return round(float(shell("cat", "/proc/uptime").split()[0]) * 1e9)


def launch():
    stop = now()
    shell("am", "force-stop", PKG)
    start = now()
    launch_result = shell("am", "start", "-W", "-n", PKG + "/com.metrolist.android.MainActivity",
                          "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER")
    if not re.search(r"^Status:\s*ok\s*$", launch_result, re.M):
        raise ValueError("Cold launch failed")
    return dict(stop_ns=stop, launch_ns=start, display_return_ns=now(), launch_ms=field(launch_result, "TotalTime"))


def chips(nodes):
    # Only export fixture ordinals/bounds. Never retain the XML.
    out = set()
    for node in nodes:
        if node.get("visible-to-user") == "false" or node.get("clickable") != "true":
            continue
        if m := re.fullmatch(r"Bench chip (\d+), chip", node.get("content-desc", "")):
            out.add((int(m[1]), *bounds(node)))
    return sorted(out) or None


def shifted(top, after):
    # Require consistent movement of unclipped rows; a partial shift can retain the first row.
    shifts = [b-y for i,b,e in top for j,y,z in after if i == j and e-b == z-y]
    if len(shifts) >= 3 and min(shifts) >= 8 and max(shifts)-min(shifts) <= 8:
        return min(shifts)
    return None


def held_match(a,b):
    # No averages or best-of retries. Agree within each block and across both variants.
    series = [a["start_anchors"], b["start_anchors"]]
    ends = [x[k]["anchors"] for x in (a,b) for k in ("first_scroll","repeat_scroll")]
    return matching(*series) and all(matching(u,v) for i,u in enumerate(ends) for v in ends[i+1:])


def early(dest, viewport, top):
    # A previous fresh-process viewport fixes the gesture. No dump before this process's first swipe.
    x,y,xx,yy=viewport
    mid = str((x+xx)//2)
    guest="/data/misc/perfetto-traces/chips-"+uuid.uuid4().hex+".pftrace"
    started=time.monotonic()
    try:
        adb("shell","perfetto","--background-wait","--txt","-c","-","-o",guest,stdin=CONFIG)
        data = launch()
        shell("input","swipe",mid,str(y+3*(yy-y)//4),mid,str(y+(yy-y)//4),"650")
        data["swipe_end_ns"]=now()
        pid=process_id(shell,PKG)
        def read():
            rect, marks=wait_for(shell,PKG,anchor)
            if rect!=viewport or pid!=process_id(shell,PKG):
                raise ValueError("Viewport or process changed")
            return marks
        first=read()
        settled=read()
        data.update(pid=int(pid),first=first,settled=settled,settled_ns=now())
        elapsed=time.monotonic()-started
        if elapsed>DURATION-3:
            raise ValueError("Trace window did not cover gesture")
        time.sleep(DURATION+2-elapsed)
        adb("pull",guest,str(dest))
        if not 1024 <= dest.stat().st_size < LIMIT-1024*1024:
            raise ValueError("Missing or potentially truncated trace")
    finally:
        shell("rm","-f",guest)
    restore_in_place(shell,PKG,pid,viewport,top,read)
    restored=read()
    if not matching(restored,top):
        raise ValueError("Top did not restore")
    data.update(trace=dest.name,trace_sha256=sha(dest),restored=restored,
                shift_px=shifted(restored,settled) if matching(first,settled) else None)
    return data


def horizontal(n):
    # Bounded identical gestures to clamped ends. An already-fitting short row is not a swipe.
    launch()
    pid=process_id(shell,PKG)
    rect,top=wait_for(shell,PKG,anchor)
    first=wait_for(shell,PKG,chips)
    if first[0][0]!=0 or first[-1][0]>=n:
        raise ValueError("Wrong chip row")
    if n==3 and [x[0] for x in first]==[0,1,2] and first[-1][3]<rect[2]:
        return dict(start=first,scope="three labels already visible; no horizontal timing")
    x,_,xx,_=rect
    y=str((first[0][2]+first[0][4])//2)
    left,right=str(x+(xx-x)//7),str(xx-(xx-x)//7)
    def drag(a,b):
        shell("input","swipe",a,y,b,y,"140")
        time.sleep(.65)
    def forward():
        shell("dumpsys","gfxinfo",PKG,"reset")
        for _ in range(3):
            drag(right,left)
        stats=frame_summary(shell("dumpsys","gfxinfo",PKG),PKG)
        end=wait_for(shell,PKG,chips)
        box,marks=wait_for(shell,PKG,anchor)
        if box!=rect or not matching(top,marks) or pid!=process_id(shell,PKG):
            raise ValueError("Horizontal route escaped viewport")
        return dict(end=end,gfxinfo=stats,at_last=end[-1][0]==n-1)
    cold=forward()
    for _ in range(3):
        drag(left,right)
    restored=wait_for(shell,PKG,chips)
    if not matching(restored,first):
        return dict(start=first,first=cold,restored=restored,valid=False)
    warm=forward()
    return dict(start=first,first=cold,restored=restored,repeat=warm,
                valid=cold["at_last"] and warm["at_last"] and matching(cold["end"],warm["end"])
                and cold["end"]!=first and min(cold["gfxinfo"]["total_frames"],warm["gfxinfo"]["total_frames"])>=10)


def compare(a,b):
    x,y=a["horizontal"],b["horizontal"]
    def agrees(values):
        return all(matching(u,v) for i,u in enumerate(values) for v in values[i+1:])
    horizontal_ok=(x.get("valid",False) and y.get("valid",False)
                   and agrees([side[k] for side in (x,y) for k in ("start","restored")])
                   and agrees([side[k]["end"] for side in (x,y) for k in ("first","repeat")]))
    return dict(held_routes=[held_match(u,v) for u,v in zip(a["held"],b["held"],strict=True)],
                horizontal=horizontal_ok,early="Inspect timestamps, PID, DN/MOVE/UP, bounds and trace loss manually.")


def run(args):
    if (os.getenv("GITHUB_ACTIONS"),os.getenv("HOME_CHIP_AB"),os.getenv("ANDROID_SERIAL"),os.getenv("TARGET_API")) != (
            "true","true","emulator-5554","35"):
        raise ValueError("Restricted to the isolated fork workflow")
    offline_runner()
    hashes={k:sha(p) for k,p in vars(args).items() if k!="out"}
    if hashes["A"]==hashes["B"]:
        raise ValueError("Candidate equals baseline")
    args.out.mkdir(exist_ok=False)
    rows={}
    report=dict(source=SOURCE,candidate=CANDIDATE,hashes=hashes,items=rows,
                head=os.environ["PR_HEAD_SHA"],size=shell("wm","size"),density=shell("wm","density"),
                scope="API35 debug, SwiftShader, process-cold, signed-out metadata only; not handset or release.")
    for key in ("A1","B1","B2","A2"):
        offline_runner()
        path=getattr(args,key[0])
        for apk in (path,args.test):
            if "Success" not in adb("install","-r","-t",str(apk)):
                raise ValueError("APK replacement failed")
        for n in ((24,3) if key[1]=="1" else (3,24)):
            seed(n)
            label=f"{key}-{n}"
            launch()
            viewport,top=wait_for(shell,PKG,anchor)
            if top[0][0]!=1:
                raise ValueError("Expected top synthetic Home row")
            print("Measuring",label,flush=True)
            data=dict(top=top,viewport=viewport)
            if key[1]=="1" and n==24:
                data["calibration"]=measure(shell,PKG,calibrate=True)
            data["early"]=early(args.out/(label+".pftrace"),viewport,top)
            data["held"]=[measure(shell,PKG) for _ in range(2 if n==24 else 1)]
            data["horizontal"]=horizontal(n)
            rows[label]=data
            (args.out/"windows.json").write_text(json.dumps(report,indent=2)+"\n")
    report["paired"]={f"{i}-{n}":compare(rows[f"A{i}-{n}"],rows[f"B{i}-{n}"]) for i in (1,2) for n in (24,3)}
    (args.out/"windows.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report["paired"],indent=2))


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("A","B","test","out"):
        parser.add_argument(name,type=Path)
    run(parser.parse_args())
