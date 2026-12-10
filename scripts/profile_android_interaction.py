#!/usr/bin/env python3
r"""Compare installed builds on the same Android device; no network or new dependencies.

Capture 20 seconds of the same scroll/navigation gesture on both builds:
    python3 scripts/profile_android_interaction.py --package <installed.package> frames

Compare repeated cold *process* launches (force-stops this app and interrupts playback):
    python3 scripts/profile_android_interaction.py --package <installed.package> startup \
        --activity <fully.qualified.MainActivity> --allow-force-stop

Use a disposable emulator/test device, identical library and network state, the same
non-debug build variant, refresh rate and temperature. Frame stats describe the
measured interaction only. This does not reset the filesystem cache or app data.
"""
import argparse
import json
import re
import statistics
import subprocess
import sys
import time


def adb(serial, *args):
    cmd = ["adb"] + (["-s", serial] if serial else []) + ["shell", *args]
    return subprocess.run(cmd, check=True, capture_output=True, text=True, timeout=60).stdout


def field(output, name):
    found = re.search(rf"^{re.escape(name)}:\s*(\d+)\b", output, re.MULTILINE)
    if not found:
        raise ValueError(f"No {name} field in Android output; cannot measure this run")
    return int(found.group(1))


def frame_summary(output, package):
    # gfxinfo may print additional service processes. Never silently report those.
    headers = list(re.finditer(r"^\*\* Graphics info for pid \d+ \[([^\]]+)\] \*\*\s*$", output, re.MULTILINE))
    matches = [i for i, header in enumerate(headers) if header.group(1) == package]
    if len(matches) != 1:
        raise ValueError("Expected exactly one main-process graphics report")
    i = matches[0]
    output = output[headers[i].end():headers[i + 1].start() if i + 1 < len(headers) else len(output)]
    count = field(output, "Total frames rendered")
    if count == 0:
        raise ValueError("No frames recorded; foreground this app and repeat a visible interaction")
    jank = field(output, "Janky frames")
    if jank > count:
        raise ValueError("Invalid Android frame counts")
    result = {"total_frames": count, "janky_frames": jank, "janky_percent": round(jank * 100 / count, 2)}
    for label in ("50th", "90th", "95th", "99th"):
        match = re.search(rf"^{label} percentile:\s*(\d+)ms\b", output, re.MULTILINE)
        if match:
            result[f"p{label[:-2]}_ms"] = int(match.group(1))
    return result


def android_name(value):
    if not re.fullmatch(r"[a-zA-Z_]\w*(\.[a-zA-Z_]\w*)+", value, re.ASCII):
        raise argparse.ArgumentTypeError("Use a fully qualified Android package or class name")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--package", required=True, type=android_name)
    parser.add_argument("--serial", help="adb device serial if more than one device is connected")
    modes = parser.add_subparsers(dest="mode", required=True)
    startup = modes.add_parser("startup")
    startup.add_argument("--activity", required=True, type=android_name)
    startup.add_argument("--allow-force-stop", required=True, action="store_true")
    startup.add_argument("--runs", type=int, choices=range(3, 21), default=5, metavar="3..20")
    frames = modes.add_parser("frames")
    frames.add_argument("--seconds", type=int, choices=range(5, 121), default=20, metavar="5..120")
    opt = parser.parse_args()
    shell = lambda *a: adb(opt.serial, *a)
    if not shell("pm", "path", opt.package).strip().startswith("package:"):
        raise ValueError("Specified app is not installed")
    out = {"package": opt.package, "sdk": shell("getprop", "ro.build.version.sdk").strip(), "mode": opt.mode}
    if opt.mode == "startup":
        times = []
        component = f"{opt.package}/{opt.activity}"
        for _ in range(opt.runs):
            shell("am", "force-stop", opt.package)
            launch = shell("am", "start", "-W", "-a", "android.intent.action.MAIN",
                           "-c", "android.intent.category.LAUNCHER", "-n", component)
            if not re.search(r"^Status:\s*ok\s*$", launch, re.MULTILINE):
                raise ValueError("Launcher did not report Status: ok")
            times.append(field(launch, "TotalTime"))
            time.sleep(1)
        out.update(process_cold_total_ms=times, median_ms=statistics.median(times))
    else:
        shell("dumpsys", "gfxinfo", opt.package, "reset")
        print(f"Repeat your interaction in the foreground app for {opt.seconds}s now.", file=sys.stderr, flush=True)
        time.sleep(opt.seconds)
        out.update(duration_s=opt.seconds, **frame_summary(shell("dumpsys", "gfxinfo", opt.package), opt.package))
    print(json.dumps(out, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"Measurement failed: {error}", file=sys.stderr)
        sys.exit(1)
