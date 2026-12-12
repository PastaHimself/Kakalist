"""One pre-launch-to-revisit trace on the fork's fresh, offline API 35 synthetic CI fixture."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from benchmark_android_library import disposable_runner, wait_for
from home_ab.nofling import anchor, matching, measure as nofling, process_id, restore_in_place
from home_trace.capture import PKG
from profile_android_interaction import field, frame_summary

SOURCE = "1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2"
LIMIT = 96 * 1024 * 1024
DURATION = 80
# Drain throughout so the startup prefix isn't silently displaced by later frames.
CONFIG = """
duration_ms: %d
buffers { size_kb: 24576 fill_policy: RING_BUFFER }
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


def layout_hint(width_px, density_dpi):
    # Source projection only. The metadata-only fixture does not seed a Speed Dial shelf.
    width = width_px * 160 / density_dpi - 32
    if not 0 < width < 480:
        return None
    cols = 2 if width < 340 else 3

    def grid_height(columns, rows):
        return ((width - 6 * (columns - 1)) / columns) * rows + (rows - 1) * 6

    return dict(scope="hypothetical BIG portrait; tile grid only, not a measured shift",
                inside_dp=round(width, 2), placeholder=[3, 3], if_speed_dial=[cols, 2],
                height_delta_dp=round(grid_height(cols, 2) - grid_height(3, 3), 2))


def stamp(shell):
    # Guest CLOCK_BOOTTIME, sampled at /proc/uptime precision (~10 ms); not exact frame boundaries.
    return round(float(shell("cat", "/proc/uptime").split()[0]) * 1e9)


def launch_home(shell):
    stop = stamp(shell)
    shell("am", "force-stop", PKG)
    launch = stamp(shell)
    status = shell("am", "start", "-W", "-n", PKG + "/com.metrolist.android.MainActivity",
                   "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER")
    if not re.search(r"^Status:\s*ok\s*$", status, re.M):
        raise ValueError("Home failed to launch")
    return dict(before_stop_ns=stop, launch_ns=launch, am_return_ns=stamp(shell),
                launch_total_ms=field(status, "TotalTime"))


def held_drag(shell, rect):
    # Same external test-APK driver as the calibrated positive control. Never run in the target.
    def apk(pkg):
        location = shell("pm", "path", pkg).strip()
        if not re.fullmatch(r"package:/[a-zA-Z0-9_=/+.~-]+/base\.apk", location):
            raise ValueError("Expected a single base APK")
        return location[len("package:"):]

    x, y, xx, yy = rect
    classpath = apk(PKG + ".test") + ":" + apk(PKG)
    args = ("env", "CLASSPATH=" + classpath, "app_process", "/system/bin",
            "com.metrolist.android.perf.HomeTouchDriver", str((x + xx) // 2),
            str(y + 3 * (yy - y) // 4), str(y + (yy - y) // 4), "3", "hold")

    def drive():
        begin = stamp(shell)
        result = shell(*args).strip()
        end = stamp(shell)
        ok = re.fullmatch(r"HOME_TOUCH_OK strokes=3 max_late_ms=(\d+)", result)
        if not ok or int(ok[1]) > 60:
            raise ValueError("Failed or late held drag")
        return dict(start_ns=begin, end_ns=end, max_input_late_ms=int(ok[1]))

    return drive


def early_swipe(shell, rect, top, prior_pid):
    # Different run. Do NOT poll the UI or reset counters before the first touch.
    x, y, xx, yy = rect
    xmid = str((x + xx) // 2)
    high, low = str(y + (yy - y) // 4), str(y + 3 * (yy - y) // 4)
    timing = launch_home(shell)
    shell("input", "swipe", xmid, low, xmid, high, "650")
    end = stamp(shell)
    viewport, marks = wait_for(shell, PKG, anchor)
    confirmed = stamp(shell)
    pid = process_id(shell, PKG)
    if pid == prior_pid or viewport != rect:
        raise ValueError("Early test requires a new process and identical viewport")

    def read():
        box, rows = wait_for(shell, PKG, anchor)
        if box != rect or process_id(shell, PKG) != pid:
            raise ValueError("Early viewport or process changed")
        return rows

    # A fully swallowed gesture is evidence too. Do not retry until a swipe happens to work.
    settled = read()
    advanced = matching(marks, settled) and marks[0][0] > top[0][0] and marks[-1][0] > top[-1][0]
    restore_in_place(shell, PKG, pid, rect, top, read)
    restored = read()
    if not matching(top, restored):
        raise ValueError("Early top failed verification")
    return dict(**timing, pid=int(pid), swipe_command_end_ns=end, rows_confirmed_by_ns=confirmed,
                post_swipe_anchors=marks, settled_anchors=settled, restored_top=restored,
                advanced=advanced, scope="One launch-to-swipe attempt. Start inferred from previous top, "
                "not observed. Confirm actual touch delivery in trace; no pre-touch content-ready claim.")


def measure(shell):
    def frames():
        return frame_summary(shell("dumpsys", "gfxinfo", PKG), PKG)

    timing = launch_home(shell)
    rect, top = wait_for(shell, PKG, anchor)
    confirmed = stamp(shell)
    if top[0][0] != 1 or top[-1][0] >= 96:
        raise ValueError("Expected first synthetic Home viewport")
    pid = process_id(shell, PKG)
    startup = frames()
    drive = held_drag(shell, rect)

    def read():
        viewport, marks = wait_for(shell, PKG, anchor)
        if viewport != rect or process_id(shell, PKG) != pid:
            raise ValueError("Viewport or process changed")
        return marks

    def forward(start):
        if not matching(start, top):
            raise ValueError("Unmatched top anchors")
        shell("dumpsys", "gfxinfo", PKG, "reset")
        drag = drive()
        counters = frames()
        end = read()
        if end[0][0] <= top[0][0] or end[-1][0] <= top[-1][0]:
            raise ValueError("Home did not advance")
        if counters["total_frames"] < 10 or "p95_ms" not in counters:
            raise ValueError("Incomplete frame evidence")
        return dict(**drag,
                    start_anchors=start, end_anchors=end, gfxinfo=counters)

    first = forward(top)
    restore_in_place(shell, PKG, pid, rect, top, read)
    repeat = forward(read())
    density = int(re.findall(r"density:\s*(\d+)", shell("wm", "density"))[-1])
    return dict(pid=int(pid), package=PKG, clock="guest boottime (10 ms stamps)", viewport_px=rect,
                anchor_units="[synthetic row number, top px, bottom px] relative to viewport",
                density_dpi=density, layout_hint=layout_hint(rect[2] - rect[0], density),
                **timing, rows_confirmed_by_ns=confirmed,
                matched_route=matching(first["end_anchors"], repeat["end_anchors"]),
                startup_gfxinfo=startup, first=first, repeat=repeat,
                scope="API35 debug synthetic; no artwork or Speed Dial. UI dump confirms rows late; not first paint. "
                      "Startup gfxinfo spans launch through confirmation. Held drag times bound the driver process, not exact touches.")


def pairs(shell):
    samples = []
    for _ in range(3):
        pair = nofling(shell, PKG)
        pair["matched_route"] = matching(pair["first_scroll"]["anchors"], pair["repeat_scroll"]["anchors"])
        samples.append(pair)
    return samples


def compiler(shell):
    # Package-specific Android 15 ART output only; do not export app paths or device logs.
    dump = shell("pm", "art", "dump", PKG)
    if f"[{PKG}]" not in dump:
        return None
    groups = re.findall(r"(?m)^\s*path: \S+/base\.apk\s+x86_64: \[status=([a-z-]+)\]", dump)
    return groups[0] if len(groups) == 1 else None


def compile_control(shell, baseline_status):
    # Last, only on the already-verified disposable offline emulator. No release or profile input.
    result = dict(scope="Same diagnostic APK, later in run. Not a release or randomized comparison.")
    try:
        before = compiler(shell)
        result["before"] = before
        if baseline_status != before or before not in ("verify", "speed-profile", "run-from-apk", "run-from-apk-fallback"):
            return dict(result, status="no verified compilation contrast")
        shell("am", "force-stop", PKG)
        response = shell("pm", "compile", "-m", "speed", "-f", PKG).strip()
        result["after"] = compiler(shell)
        if response != "Success" or result["after"] != "speed":
            return dict(result, status="speed compilation not verified")
        samples = pairs(shell)
        if compiler(shell) != "speed":
            return dict(result, status="compiler state changed")
        return dict(result, status="speed verified", samples=samples)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        return dict(result, status="optional control unavailable", error=type(error).__name__)


def capture(cmd, folder, benchmark):
    def shell(*args):
        return cmd("shell", *args)

    sdk, _ = disposable_runner(shell, PKG)
    if sdk != 35 or shell("settings", "get", "global", "wifi_on").strip() != "0":
        raise ValueError("Requires offline API35 emulator")
    samples = json.loads(benchmark.read_text())
    if not samples["build"].startswith("source=" + SOURCE + ";") or len(samples["samples"]) != 3:
        raise ValueError("Unmatched Home sample provenance")
    try:
        baseline_status = compiler(shell)
    except (OSError, subprocess.SubprocessError):
        baseline_status = None
    calibration = nofling(shell, PKG, calibrate=True)
    baseline = pairs(shell)
    guest = "/data/misc/perfetto-traces/kakalist-" + uuid.uuid4().hex + ".pftrace"
    try:
        started = time.monotonic()
        cmd("shell", "perfetto", "--background-wait", "--txt", "-c", "-", "-o", guest, stdin=CONFIG)
        result = measure(shell)
        result["early"] = early_swipe(shell, result["viewport_px"], result["first"]["start_anchors"],
                                      str(result["pid"]))
        elapsed = time.monotonic() - started
        if elapsed > DURATION - 3:
            raise ValueError("Gesture sequence outlasted the trace budget")
        # Flush after recording, outside measured windows.
        time.sleep(DURATION + 2 - elapsed)
        folder.mkdir(exist_ok=False)
        dest = folder / "startup.pftrace"
        cmd("pull", guest, str(dest))
        if not 1024 <= dest.stat().st_size < LIMIT - 1024 * 1024:
            raise ValueError("Missing or potentially truncated capture")
        result["trace_sha256"] = hashlib.sha256(dest.read_bytes()).hexdigest()
        result["untraced_benchmark"] = samples
        result["calibration"] = calibration
        result["held_pairs"] = baseline
    finally:
        shell("rm", "-f", guest)
    result["baseline_compiler"] = baseline_status
    result["compile_control"] = compile_control(shell, baseline_status)
    (folder / "window.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", choices=["emulator-5554"], required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--benchmark", type=Path, required=True)
    args = parser.parse_args()

    def command(*parts, stdin=None):
        limit = 180 if parts[:3] == ("shell", "pm", "compile") else 60
        return subprocess.run(["adb", "-s", args.serial, *parts], input=stdin, text=True,
                              capture_output=True, check=True, timeout=limit).stdout

    capture(command, args.out, args.benchmark)
