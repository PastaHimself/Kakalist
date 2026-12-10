#!/usr/bin/env python3
"""Measure real Home on a fresh, signed-out, offline English disposable debug emulator.

Install matching app and instrumentation APKs. Run once per fresh profile, after app install:
python3 scripts/benchmark_android_home.py --disposable-emulator --package com.metrolist.music.debug --build-label REV

The fixture writes cached local track METADATA only: no network images, decoding, playback or login.
Each sample force-stops the process, launches the real MainActivity on Home, then measures its first
forward scroll and a repeat over the same visible range without restarting. TotalTime is Android
launch-to-initial-display, not content-ready time. gfxinfo is process-wide. Reject blank Home, wrong
screen, no advance, differing revisit anchors and missing frame data. Compare A/B only with matching
hardware/GPU, refresh, ABI, SDK, app variant, fixture, orientation and thermal conditions. These
debug-emulator numbers do not establish device/release performance or blame the user's reported lag.
"""
import argparse
import json
import re
import statistics
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

from benchmark_android_library import bounds, disposable_runner, fixture_passed, wait_for
from profile_android_interaction import adb, android_name, field, frame_summary

FIXTURE = "com.metrolist.android.perf.HomeMenuPerfFixture"
METHOD = "seedSignedOutHome"
ROW = re.compile(r"\bBench track (\d{3})\b")


def viewport(nodes):
    choices = []
    for node in nodes:
        if node.get("scrollable") != "true":
            continue
        r = bounds(node)
        rows = set()
        for child in node.iter("node"):
            matches = ROW.findall(" ".join(child.get(k, "") for k in ("text", "content-desc")))
            if not matches or child.get("visible-to-user") == "false":
                continue
            b = bounds(child)
            if max(b[0], r[0]) < min(b[2], r[2]) and max(b[1], r[1]) < min(b[3], r[3]):
                rows.update(map(int, matches))
        if rows:
            choices.append((r[3] - r[1], r, min(rows), max(rows)))
    return max(choices)[1:] if choices else None


def sample(shell, pkg):
    shell("am", "force-stop", pkg)
    launch = shell("am", "start", "-W", "-n", pkg + "/com.metrolist.android.MainActivity",
                   "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER")
    if not re.search(r"^Status:\s*ok\s*$", launch, re.M):
        raise ValueError("Home launcher failed")
    ms = field(launch, "TotalTime")
    rect, first, last = wait_for(shell, pkg, viewport)
    if first != 1 or last >= 96:
        raise ValueError("Expected top of the original Home fixture")
    x, y, xx, yy = rect
    x = str((x + xx) // 2)
    high, low = str(y + (yy-y)//4), str(y + 3*(yy-y)//4)

    def gesture(reverse=False):
        a,b = (high,low) if reverse else (low,high)
        shell("input", "swipe", x, a, x, b, "385")
        time.sleep(0.35)

    def forward():
        shell("dumpsys", "gfxinfo", pkg, "reset")
        for _ in range(3):
            gesture()
        result = frame_summary(shell("dumpsys", "gfxinfo", pkg), pkg)
        _, f, l = wait_for(shell, pkg, viewport)
        if f <= first or l <= last or result["total_frames"] < 10 or "p95_ms" not in result:
            raise ValueError("Home did not visibly advance or lacked frame evidence")
        return dict(first=f, last=l, **result)

    cold = forward()
    for _ in range(10):
        gesture(reverse=True)
        if wait_for(shell, pkg, viewport) == (rect, first, last):
            break
    else:
        raise ValueError("Home did not return to the original viewport")
    warm = forward()
    return dict(launch_total_ms=ms, start_rows=[first,last], first_scroll=cold, repeat_scroll=warm)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--disposable-emulator", required=True, action="store_true")
    parser.add_argument("--package", required=True, type=android_name)
    parser.add_argument("--serial")
    parser.add_argument("--no-fling", action="store_true", help="Require API35 test APK gesture driver and calibration")
    parser.add_argument("--runs", type=int, choices=range(3,11), default=5)
    parser.add_argument("--build-label", required=True)
    args = parser.parse_args()
    shell = lambda *cmd: adb(args.serial, *cmd)
    sdk, runner = disposable_runner(shell, args.package)
    if sdk >= 30 and shell("settings", "get", "global", "wifi_on").strip() != "0":
        raise ValueError("Disable Wi-Fi as well as enabling airplane mode before seeding")
    fixture_passed(shell("am", "instrument", "-w", "-r", "-e", "syntheticPerf", "1",
                         "-e", "class", f"{FIXTURE}#{METHOD}", runner), FIXTURE, METHOD)
    shell("am", "force-stop", args.package)
    verify = "verifySeedSurvivesFreshProcess"
    fixture_passed(shell("am", "instrument", "-w", "-r", "-e", "syntheticPerf", "1",
                         "-e", "class", f"{FIXTURE}#{verify}", runner), FIXTURE, verify)
    run = sample
    calibration = None
    if args.no_fling:
        from home_ab.nofling import measure
        if sdk != 35:
            raise ValueError("No-fling driver is scoped to API 35")
        calibration = measure(shell, args.package, calibrate=True)
        run = measure
    run(shell, args.package)  # discard warm-up
    runs = [run(shell, args.package) for _ in range(args.runs)]
    print(json.dumps(dict(build=args.build_label, calibration=calibration, sdk=sdk, abi=shell("getprop","ro.product.cpu.abi").strip(),
                          resolution=shell("wm","size").strip(), density=shell("wm","density").strip(),
                          samples=runs, median_launch_total_ms=statistics.median(r["launch_total_ms"] for r in runs),
                          median_frame_p95_ms={k:statistics.median(r[k]["p95_ms"] for r in runs)
                                               for k in ("first_scroll","repeat_scroll")}), indent=2))

if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError, ET.ParseError) as error:
        sys.exit(f"Benchmark failed: {error}")
