"""Strict local validation for one private debug APK and a disposable API-35 AVD."""
import base64
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from benchmark_android_library import disposable_runner, fixture_passed
from phone_perf.offline import wait_offline

PKG = "com.metrolist.music.debug"
SEED = "com.metrolist.android.perf.HomeMenuPerfFixture"
TEST = "com.metrolist.android.perf.LateHomeControl"
ORDER = (("immediate", 96), ("late", 288), ("late", 96), ("immediate", 288),
         ("timeout", 96), ("recreate", 96))


def require(value, message):
    if not value:
        raise ValueError(message)


def one(pattern, text):
    found = re.findall(pattern, text, re.M)
    require(len(found) == 1, "Missing/ambiguous " + pattern)
    return found[0]


def check_report(mode, paint, released, digest, text):
    require(0 <= paint < 20_000, "No timely skeleton commit")
    if mode == "recreate":
        require(not text and digest == "-" and released == -1, "Unexpected lifecycle result")
        return
    require(text.startswith("Kakalist #8 probe v3, API 35, ") and "savedActivity=false" in text,
            "Missing cold v3 session")
    require("initial loading/restoring/error/content=true/true/false/false" in text,
            "Not an initial skeleton")
    if mode == "timeout":
        require(released == -1 and digest == "-" and "shelf=na end=20000" in text
                and "postShelf=na crossShelf=na paintAtOrAfter=na" in text
                and "partial" in text and "cacheSet=" not in text and "primarySet=" not in text,
                "No-shelf control did not time out cleanly")
        return
    require(mode in ("immediate", "late") and re.fullmatch("[0-9a-f]{64}", digest), "Missing populated rows")
    require(5500 <= released - paint <= 6500 if mode == "late" else 0 <= released - paint <= 1000,
            "Wrong release window")
    splash, home, shelf, end = map(int, one(r"^splash=(\d+) home=(\d+) shelf=(\d+) end=(\d+)$", text))
    commit = int(one(r"\bcacheSet=(\d+):1/", text))
    require(max(splash, home) <= paint <= released <= commit <= shelf and end == shelf + 2000,
            "Cache commit or complete follow-up absent")
    require("primarySet=" not in text and " root=" in text and " paint=" in text and " miss=" in text,
            "Unexpected or absent source")
    after, cross, drawn = map(int, one(r"^postShelf=(\d+) crossShelf=(\d+) paintAtOrAfter=(\d+)$", text))
    require(after > 0 and drawn > 0, "Quiescent or incomplete post-shelf evidence")
    require("lostCallbacks=0 invalid=0 overflow=0 ·" in text and " cut=0 lost=0" in text,
            "Lost callbacks or incomplete spans")
    regular, over, known = map(int, one(r"^nonFirst n=(\d+) over=(\d+)/(\d+)$", text))
    require(regular == known and over <= known and after <= known, "Incomplete regular frames")
    # Earlier shimmer paint spans can legitimately age out. Never claim coverage for those.
    key = "atShelf" if "atShelf@" in text or "atShelf=same as " in text else "nearestNotCrossing"
    if cross > 0:
        require(key == "atShelf", "Missing crossing detail")
    alias = re.findall("^" + key + r"=same as (\w+)$", text, re.M)
    if alias:
        key = alias[0]
    detail = one("^" + key + r"@\d+ .+\n(delayOverlap=.+\nwholeOverlap=.+)$", text)
    require("unknown" not in detail and "partial" not in detail and "outsideScope" not in detail
            and not re.search(r"outside=[1-9]", detail) and "=na" not in detail,
            "Incomplete span coverage near shelf")


def result(raw, mode, size):
    require(len(raw) < 128 * 1024, "Oversized transcript")
    raw = raw.replace("\r", "")
    match = re.search(r"^INSTRUMENTATION_STATUS: late_home=([^\n]+)\nINSTRUMENTATION_STATUS_CODE: 2$", raw, re.M)
    require(match and raw.count("late_home=") == 1, "Missing bounded status event")
    fixture_passed(raw[:match.start()] + raw[match.end():], TEST, "isolated")
    name, n, paint, release, digest, encoded = match[1].split("|")
    require(name == mode and n == str(size), "Wrong trial")
    text = base64.b64decode(encoded, validate=True).decode()
    require(len(text) <= 8192, "Unbounded probe report")
    return dict(mode=mode, size=size, painted=int(paint), released=int(release), digest=digest, report=text)


def check_pairs(results):
    require([(r["mode"], r["size"]) for r in results] == list(ORDER), "Missing control")
    for count in (96, 288):
        require(len({x["digest"] for x in results if x["size"] == count and
                     x["mode"] in ("immediate", "late")}) == 1, "Viewport differed")


def run(directory):
    require(os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("ANDROID_SERIAL") == "emulator-5554",
            "Disposable runner only")
    require({n for _, n in socket.if_nameindex()} == {"lo"}, "Expected isolated network namespace")

    def shell(*args):
        return subprocess.run(["adb", "-s", "emulator-5554", "shell", *args],
            text=True, capture_output=True, timeout=56, check=True).stdout.replace("\r", "")

    sdk, component = disposable_runner(shell, PKG)
    require(sdk == 35 and shell("getprop", "ro.product.cpu.abi").strip() == "x86_64", "Wrong API or ABI")
    wait_offline(shell)
    output = Path(directory)
    output.mkdir(exist_ok=False)
    results, errors = [], []
    for mode, count in ORDER:
        # Each arm is independently seeded, then explicitly force-stopped. No account or real data.
        require(shell("pm", "clear", PKG).strip() == "Success", "Fresh emulator profile missing")
        seed = shell("am", "instrument", "-w", "-r", "-e", "syntheticPerf", "1",
                     "-e", "class", SEED + "#seedSignedOutHome", component)
        fixture_passed(seed, SEED, "seedSignedOutHome")
        shell("am", "force-stop", PKG)
        raw = shell("am", "instrument", "-w", "-r", "-e", "syntheticLateHome", "1",
                    "-e", "mode", mode, "-e", "tracks", str(count), "-e", "class", TEST + "#isolated", component)
        item = result(raw, mode, count)
        try:
            check_report(mode, item["painted"], item["released"], item["digest"], item["report"])
        except ValueError as exc:
            errors.append(f"{mode}/{count}: {exc}")
            item["rejected"] = str(exc)
        results.append(item)
        (output / "trials.json").write_text(json.dumps(results, indent=2))
        wait_offline(shell)
    check_pairs(results)
    require(not errors, "; ".join(errors))
    (output / "complete").write_text("API35 offline debug only. No causal inference or handset claim.\n")


if __name__ == "__main__":
    run(sys.argv[1])
