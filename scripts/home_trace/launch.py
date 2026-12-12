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
from home_ab.nofling import anchor, matching, process_id, restore_in_place
from home_trace.capture import PKG
from profile_android_interaction import field, frame_summary

SOURCE = "1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2"
LIMIT = 96 * 1024 * 1024
DURATION = 65
# Drain throughout so the startup prefix isn't silently displaced by later frames.
CONFIG = """
duration_ms: %d
buffers { size_kb: 24576 fill_policy: RING_BUFFER }
write_into_file: true
file_write_period_ms: 1000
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


def measure(shell):
    # Guest CLOCK_BOOTTIME, sampled at /proc/uptime precision (~10 ms); not exact frame boundaries.
    def stamp():
        return round(float(shell("cat", "/proc/uptime").split()[0]) * 1e9)

    def frames():
        return frame_summary(shell("dumpsys", "gfxinfo", PKG), PKG)

    stop = stamp()
    shell("am", "force-stop", PKG)
    launch = stamp()
    status = shell("am", "start", "-W", "-n", PKG + "/com.metrolist.android.MainActivity",
                   "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER")
    if not re.search(r"^Status:\s*ok\s*$", status, re.M):
        raise ValueError("Home failed to launch")
    displayed = stamp()
    rect, top = wait_for(shell, PKG, anchor)
    confirmed = stamp()
    if top[0][0] != 1 or top[-1][0] >= 96:
        raise ValueError("Expected first synthetic Home viewport")
    pid = process_id(shell, PKG)
    startup = frames()
    x, y, xx, yy = rect
    xmid = str((x + xx) // 2)
    high, low = str(y + (yy - y) // 4), str(y + 3 * (yy - y) // 4)

    def read():
        viewport, marks = wait_for(shell, PKG, anchor)
        if viewport != rect or process_id(shell, PKG) != pid:
            raise ValueError("Viewport or process changed")
        return marks

    def forward(start):
        if not matching(start, top):
            raise ValueError("Unmatched top anchors")
        shell("dumpsys", "gfxinfo", PKG, "reset")
        gestures = []
        for _ in range(3):
            begin = stamp()
            shell("input", "swipe", xmid, low, xmid, high, "385")
            gestures.append([begin, stamp()])
            time.sleep(.35)
        end_ns = stamp()
        counters = frames()
        end = read()
        if end[0][0] <= top[0][0] or end[-1][0] <= top[-1][0]:
            raise ValueError("Home did not advance")
        if counters["total_frames"] < 10 or "p95_ms" not in counters:
            raise ValueError("Incomplete frame evidence")
        return dict(start_ns=gestures[0][0], end_ns=end_ns, gestures_ns=gestures,
                    start_anchors=start, end_anchors=end, gfxinfo=counters)

    first = forward(top)
    restore_in_place(shell, PKG, pid, rect, top, read)
    repeat = forward(read())
    density = int(re.findall(r"density:\s*(\d+)", shell("wm", "density"))[-1])
    return dict(pid=int(pid), package=PKG, clock="guest boottime (10 ms stamps)", viewport_px=rect,
                anchor_units="[synthetic row number, top px, bottom px] relative to viewport",
                density_dpi=density, layout_hint=layout_hint(xx - x, density),
                before_stop_ns=stop, launch_ns=launch, am_return_ns=displayed,
                launch_total_ms=field(status, "TotalTime"), rows_confirmed_by_ns=confirmed,
                startup_gfxinfo=startup, first=first, repeat=repeat,
                scope="API35 debug synthetic; no artwork or Speed Dial. UI dump confirms rows late; not first paint. "
                      "Startup gfxinfo spans launch through confirmation. Compare gesture ends before claiming parity.")


def capture(cmd, folder, benchmark):
    def shell(*args):
        return cmd("shell", *args)

    sdk, _ = disposable_runner(shell, PKG)
    if sdk != 35 or shell("settings", "get", "global", "wifi_on").strip() != "0":
        raise ValueError("Requires offline API35 emulator")
    samples = json.loads(benchmark.read_text())
    if not samples["build"].startswith("source=" + SOURCE + ";") or len(samples["samples"]) != 3:
        raise ValueError("Unmatched Home sample provenance")
    guest = "/data/misc/perfetto-traces/kakalist-" + uuid.uuid4().hex + ".pftrace"
    try:
        started = time.monotonic()
        cmd("shell", "perfetto", "--background-wait", "--txt", "-c", "-", "-o", guest, stdin=CONFIG)
        result = measure(shell)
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
        (folder / "window.json").write_text(json.dumps(result, indent=2) + "\n")
    finally:
        shell("rm", "-f", guest)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", choices=["emulator-5554"], required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--benchmark", type=Path, required=True)
    args = parser.parse_args()

    def command(*parts, stdin=None):
        return subprocess.run(["adb", "-s", args.serial, *parts], input=stdin, text=True,
                              capture_output=True, check=True, timeout=60).stdout

    capture(command, args.out, args.benchmark)
