#!/usr/bin/env python3
r"""Measure a cold Library launch and three identical swipes in its 48-track synthetic saved set.

ONLY on an English, offline disposable Android emulator, using the matching app + instrumentation
APKs (RUST_QUEUE_JNI enabled). Run AFTER functional session tests, once per disposable profile:
python3 scripts/benchmark_android_library.py --disposable-emulator --package com.metrolist.music.debug \
    --build-label <tested-commit> --runs 5 > library-perf.json

Compare identical API, ABI, AVD, rendering backend, resolution, refresh rate, variant and toolchain.
Apply the test-only seed to both A and B. One unrecorded warm-up plus --runs force-stopped *process*
launches (not cold disk). Each startup is the original MainActivity opened directly on Library.
Each scroll measures the original Compose dialog via process-wide gfxinfo, not just its LazyColumn.
Compare medians of separate runs and inspect individual samples. Never compare API 24 to API 35,
GPU-emulated debug to physical release, or infer a phone FPS improvement from this fixture.
No user data, screenshots, saved UI dumps, analytics, network service, or published artifacts.
"""
import argparse
import json
import re
import statistics
import subprocess
import sys
import time
import uuid
import xml.etree.ElementTree as ET

from profile_android_interaction import adb, android_name, field, frame_summary

FIXTURE = "com.metrolist.android.perf.SavedLibraryPerfFixture"
METHOD = "seedFortyEightTrackSet"


def fixture_passed(transcript, fixture=FIXTURE, method=METHOD):
    lines = [s.strip() for s in transcript.splitlines() if s.strip()]
    states = [s for s in lines if s.startswith("INSTRUMENTATION_STATUS_CODE:")]
    classes = [s for s in lines if s.startswith("INSTRUMENTATION_STATUS: class=")]
    methods = [s for s in lines if s.startswith("INSTRUMENTATION_STATUS: test=")]
    if not (states == ["INSTRUMENTATION_STATUS_CODE: 1", "INSTRUMENTATION_STATUS_CODE: 0"]
            and classes == ["INSTRUMENTATION_STATUS: class=" + fixture] * 2
            and methods == ["INSTRUMENTATION_STATUS: test=" + method] * 2
            and [s for s in lines if s.startswith("OK (")] == ["OK (1 test)"]
            and [s for s in lines if s.startswith("INSTRUMENTATION_CODE:")] == ["INSTRUMENTATION_CODE: -1"]
            and lines[-1:] == ["INSTRUMENTATION_CODE: -1"]
            and not any(re.search("FAILURES!!!|INSTRUMENTATION_FAILED|INSTRUMENTATION_ABORTED|shortMsg=|INSTRUMENTATION_STATUS: stack=", s) for s in lines)):
        raise ValueError("Synthetic benchmark fixture did not report one complete, unskipped success")


def tree(shell):
    # adb shell may not allocate a TTY. Delete this emulator-only snapshot even on failure.
    temp = "/data/local/tmp/kakalist-perf-" + uuid.uuid4().hex + ".xml"
    try:
        shell("uiautomator", "dump", temp)
        raw = shell("cat", temp)
    finally:
        shell("rm", "-f", temp)
    a, b = raw.find("<hierarchy"), raw.rfind("</hierarchy>")
    if not (0 <= a < b):
        raise ValueError("Android did not return an active accessibility hierarchy")
    return ET.fromstring(raw[a:b + len("</hierarchy>")])


def nodes(root, package):
    return [n for n in root.iter("node") if n.get("package") == package]


def bounds(node):
    m = re.fullmatch(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", node.get("bounds", ""))
    if not m:
        raise ValueError("Missing or invalid bounds for an app control")
    x, y, xx, yy = map(int, m.groups())
    if not (x < xx and y < yy):
        raise ValueError("Empty app control bounds")
    return x, y, xx, yy


def label_pattern(node, expr):
    return any(expr.fullmatch(node.get(k, "")) for k in ("text", "content-desc"))


def wait_for(shell, package, lookup):
    end = time.monotonic() + 30
    attempts = transient = 0
    app_nodes = scrollables = bench_tracks = bench_shelves = other_windows = 0
    while time.monotonic() < end:
        attempts += 1
        try:
            hierarchy = tree(shell)
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired, ET.ParseError, ValueError):
            # UI Automator can return success without writing its file during a window transition.
            transient += 1
            time.sleep(0.25)
            continue
        ns = nodes(hierarchy, package)
        app_nodes = len(ns)
        other_windows = int(any(n.get("package") not in (package, None) for n in hierarchy.iter("node")))
        scrollables = sum(n.get("scrollable") == "true" for n in ns)
        labels = [" ".join(n.get(k, "") for k in ("text","content-desc")) for n in ns]
        bench_tracks = sum("Bench track " in label for label in labels)
        bench_shelves = sum("Bench shelf " in label for label in labels)
        found = lookup(ns)
        if found is not None:
            return found
        time.sleep(0.15)
    # Counts and booleans only: never print accessibility text, UI XML or account data.
    raise ValueError(f"Expected control {lookup.__name__} absent: {attempts=} {transient=} "
                     f"{app_nodes=} {scrollables=} {bench_tracks=} {bench_shelves=} {other_windows=}")


def tap(shell, package, pattern):
    regex = re.compile(pattern)
    node = wait_for(shell, package, lambda ns: next((n for n in ns if label_pattern(n, regex)), None))
    x, y, xx, yy = bounds(node)
    shell("input", "tap", str((x + xx) // 2), str((y + yy) // 2))


def tracked_region(ns):
    # Derive gesture geometry from the *same* scroll container that exposes fixture tracks.
    for n in ns:
        if n.get("scrollable") != "true":
            continue
        tracks = []
        for child in n.iter("node"):
            for k in ("text", "content-desc"):
                m = re.fullmatch(r"Track (\d+)(?: · same audio as track 1)?", child.get(k, ""))
                if m:
                    tracks.append(int(m.group(1)))
        if tracks:
            return bounds(n), min(tracks), max(tracks)
    return None


def sample(shell, pkg, activity, library_action):
    shell("am", "force-stop", pkg)
    started = shell("am", "start", "-W", "-n", f"{pkg}/{activity}", "-a", library_action)
    if not re.search(r"^Status:\s*ok\s*$", started, re.MULTILINE):
        raise ValueError("Android did not launch Library")
    total_ms = field(started, "TotalTime")
    tap(shell, pkg, "New playlist")
    tap(shell, pkg, "Browse saved offline sets")
    tap(shell, pkg, r"Set [a-f0-9]{10} · 48 tracks")
    rect, first, last = wait_for(shell, pkg, tracked_region)
    if first != 1 or last >= 48:
        raise ValueError("Expected first page of a scrollable synthetic playlist")
    x, y, xx, yy = rect
    xmid = (x + xx) // 2
    low, high = y + (yy - y) * 3 // 4, y + (yy - y) // 4
    if low - high < 20:
        raise ValueError("Track list is too short for a meaningful swipe")
    time.sleep(0.4)  # allow the dialog opening animation to settle before the counter reset
    shell("dumpsys", "gfxinfo", pkg, "reset")
    for _ in range(3):
        shell("input", "swipe", str(xmid), str(low), str(xmid), str(high), "385")
        time.sleep(0.2)
    result = frame_summary(shell("dumpsys", "gfxinfo", pkg), pkg)
    _, final_first, final_last = wait_for(shell, pkg, tracked_region)
    if final_last <= last or final_first <= first or result["total_frames"] < 10:
        raise ValueError("Gesture did not visibly advance the synthetic list or capture enough frames")
    if "p95_ms" not in result:
        raise ValueError("No Android p95 frame time for this interaction")
    return dict(library_launch_total_ms=total_ms, first_before=first, first_after=final_first,
                last_before=last, last_after=final_last, **result)


def disposable_runner(shell, package):
    if (shell("getprop", "ro.kernel.qemu").strip() != "1" and shell("getprop", "ro.boot.qemu").strip() != "1"):
        raise ValueError("Refusing to seed a physical or unidentified device")
    sdk = int(shell("getprop", "ro.build.version.sdk").strip())
    if sdk >= 30 and shell("settings", "get", "global", "airplane_mode_on").strip() != "1":
        raise ValueError("Enable airplane mode in the disposable emulator first")
    if sdk < 30:
        # Match the existing API 24 runner: host ADB and emulator inside the same loopback-only netns.
        import socket
        from pathlib import Path
        if {n for _, n in socket.if_nameindex()} != {"lo"} or Path("/proc/net/route").read_text().splitlines()[1:]:
            raise ValueError("API 24 requires the existing loopback-only host namespace")
    target = re.compile(r"^instrumentation:([a-zA-Z0-9_.]+/[a-zA-Z0-9_.]+) \(target=" + re.escape(package) + r"\)$")
    runners = [m.group(1) for line in shell("cmd", "package", "list", "instrumentation").splitlines()
               if (m := target.fullmatch(line.strip()))]
    if len(runners) != 1:
        raise ValueError("Expected exactly one installed instrumentation runner for this package")
    return sdk, runners[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--disposable-emulator", action="store_true", required=True)
    parser.add_argument("--package", required=True, type=android_name)
    parser.add_argument("--serial")
    parser.add_argument("--build-label", required=True)
    parser.add_argument("--activity", type=android_name, default="com.metrolist.android.MainActivity")
    parser.add_argument("--library-action", type=android_name, default="com.metrolist.music.action.LIBRARY")
    parser.add_argument("--runs", type=int, choices=range(3, 11), default=5, metavar="3..10")
    args = parser.parse_args()
    shell = lambda *cmd: adb(args.serial, *cmd)
    sdk, runner = disposable_runner(shell, args.package)
    transcript = shell("am", "instrument", "-w", "-r", "-e", "syntheticPerf", "1",
                       "-e", "class", f"{FIXTURE}#{METHOD}", runner)
    fixture_passed(transcript)
    warmup = sample(shell, args.package, args.activity, args.library_action)
    runs = [sample(shell, args.package, args.activity, args.library_action) for _ in range(args.runs)]
    summary = {k: statistics.median(r[k] for r in runs)
               for k in ("library_launch_total_ms", "p95_ms", "janky_percent")}
    print(json.dumps({"build_label": args.build_label, "sdk": sdk,
                      "abi": shell("getprop", "ro.product.cpu.abi").strip(),
                      "hardware": shell("getprop", "ro.hardware").strip(),
                      "resolution": shell("wm", "size").strip(), "density": shell("wm", "density").strip(),
                      "swipes_per_sample": 3, "warmup_excluded": warmup, "samples": runs,
                      "median_of_runs": summary}, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, ET.ParseError, subprocess.SubprocessError) as error:
        print(f"Benchmark failed: {error}", file=sys.stderr)
        sys.exit(1)
