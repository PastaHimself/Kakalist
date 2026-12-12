"""One disposable #11 test pair. Only fixed labels and numeric aggregates can leave this grader."""
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from home_late.control import (one, require, checked_result, check_report, fixture_passed,
                               disposable_runner, wait_offline, PKG, SEED, TEST)

ORDER = ("off", "on", "on", "off")
OWNERS = {"chip", "song", "header", "speed", "masthead", "coverRail", "carousel", "grid",
          "listShelf", "shelfBuild", "publish", "wrapped", "other"}
ENGINE = {"text", "lazy", "subcompose", "material", "layout", "compose", "draw", "other"}


def histogram(encoded, allowed, n, known):
    result = {}
    if encoded != "none":
        for pair in encoded.split(","):
            m = re.fullmatch(r"([a-zA-Z]{1,14}):([1-9][0-9]{0,3})", pair)
            require(m and m[1] in allowed and m[1] not in result, "Invalid bucket")
            result[m[1]] = int(m[2])
    require(sum(result.values()) == n and n - result.get("other", 0) == known, "Invalid total")
    return result


def decode(token, wall):
    m = re.fullmatch(r"v([23]);n=([0-9]{1,4});gapUs=([0-9]{1,7});spanUs=([0-9]{1,7});"
                     r"specific=([0-9]{1,4});framework=([0-9]{1,4});owner=([^;]+);engine=([^;]+)", token)
    require(m, "Unsupported ART receipt")
    version, n, gap, span, specific, framework = map(int, m.groups()[:6])
    require(0 < gap <= span == (wall - 1) * 1000 and n <= 500 and gap * (n + 1) >= span,
            "Unaligned root window")
    owner = histogram(m[7], OWNERS, n, specific)
    engine = histogram(m[8], ENGINE, n, framework)
    return dict(version=version, changes=n, gapUs=gap, spanUs=span, specific=specific,
                framework=framework, owner=owner, engine=engine)


def receipt(raw, arm):
    require(arm in ORDER and len(raw) < 128 * 1024, "Unexpected trial")
    raw = raw.replace("\r", "")
    match = re.search(r"^INSTRUMENTATION_STATUS: late_home=[^\n]+(\|([^\n|]{1,768}))$", raw, re.M)
    require(match and raw.count("late_home=") == 1, "Missing sampling receipt")
    token = match[2]
    base = raw[:match.start(1)] + raw[match.end(1):]
    item = checked_result(base, "late", 96)
    release, report = item["released"], item["report"]
    check_report("late", item["painted"], release, item["digest"], report)
    shelf = int(one(r"^splash=\d+ home=\d+ shelf=(\d+) end=\d+$", report))
    commit = int(one(r"\bcacheSet=(\d+):1/", report))
    wall, cpu, at = map(int, one(r" root=\d+:\d+/(\d+)/(\d+)@(\d+)", report))
    require(2 <= wall <= 2000 and 0 < cpu <= wall + 1 and commit <= at and at + wall <= shelf,
            "No gated populated root")
    trial = dict(arm=arm, releaseToShelfMs=shelf - release, commitToShelfMs=shelf - commit,
                 rootWallMs=wall, rootCpuMs=cpu)
    if arm == "on":
        trial["art"] = decode(token, wall)
    else:
        require(token == "control", "Control was instrumented")
    return item["digest"], trial


def informative(data):
    return (data["changes"] >= 8 and data["gapUs"] <= min(60000, data["spanUs"] // 3)
            and data["specific"] >= 3 and data["framework"] >= 4)


def rejection(raw):
    # No exception text, received methods, paths, status payload or service output.
    if "ArtStacks.kt:" in raw:
        return "unsupported_art_trace"
    if "HomeSampler.kt:" in raw:
        return "sampling_or_timing_guard"
    if "late_home=" in raw:
        return "coverage_or_receipt_guard"
    return "runner_or_fixture_failure"


def paired(off, on):
    return {metric: round((on[metric] - off[metric]) * 100 / off[metric], 1)
            for metric in ("releaseToShelfMs", "rootWallMs", "rootCpuMs")}


def unstable(off, on):
    return any(4 * abs(on[k] - off[k]) > off[k] for k in ("releaseToShelfMs", "rootWallMs", "rootCpuMs"))


def compare(trials):
    require(tuple(t["arm"] for t in trials) == ORDER, "Missing arm")
    controls = ((trials[0], trials[1]), (trials[3], trials[2]))
    pairs = [paired(off, on) for off, on in controls]
    first, second = [t["art"] for t in trials if t["arm"] == "on"]
    repeated = sorted(key for key in OWNERS - {"other", "shelfBuild", "publish"}
                      if min(first["owner"].get(key, 0), second["owner"].get(key, 0)) >= 2)
    if not (informative(first) and informative(second) and first["version"] == second["version"]):
        status = "insufficient"
    elif any(unstable(off, on) for off, on in controls):
        status = "perturbed_or_unstable"
    elif not repeated:
        status = "no_repeated_component"
    else:
        status = "candidate_only"
    return dict(status=status, pairedOnMinusOffPct=pairs,
                repeatedComponents=repeated if status == "candidate_only" else [])


def run(directory):
    require(os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("ANDROID_SERIAL") == "emulator-5554",
            "Disposable runner only")
    require({n for _, n in socket.if_nameindex()} == {"lo"}, "Expected isolated network namespace")
    require(os.geteuid() != 0, "Unprivileged runner only")

    def shell(*args):
        return subprocess.run(["adb", "-s", "emulator-5554", "shell", *args],
                              text=True, capture_output=True, timeout=56, check=True).stdout.replace("\r", "")

    sdk, component = disposable_runner(shell, PKG)
    require(sdk == 35 and shell("getprop", "ro.product.cpu.abi").strip() == "x86_64", "Wrong API or ABI")
    wait_offline(shell)
    output = Path(directory)
    output.mkdir(exist_ok=False)
    def record(status, **fields):
        (output / "assessment.json").write_text(json.dumps(dict(status=status, **fields), indent=2))

    trials = []
    expected = None
    for arm in ORDER:
        record("incomplete", attempt=len(trials) + 1)
        require(shell("pm", "clear", PKG).strip() == "Success", "Fresh emulator profile missing")
        try:
            seed = shell("am", "instrument", "-w", "-r", "-e", "syntheticPerf", "1",
                         "-e", "class", SEED + "#seedSignedOutHome", component)
            fixture_passed(seed, SEED, "seedSignedOutHome")
            shell("am", "force-stop", PKG)
            raw = shell("am", "instrument", "-w", "-r", "-e", "syntheticLateHome", "1",
                        "-e", "mode", "late", "-e", "tracks", "96", "-e", "sampler", arm,
                        "-e", "class", TEST + "#isolated", component)
            try:
                digest, trial = receipt(raw, arm)
            except Exception:
                record(rejection(raw), attempt=len(trials) + 1)
                raise
        finally:
            # Even on timeout or a parser failure, destroy the synthetic profile.
            shell("am", "force-stop", PKG)
            require(shell("pm", "clear", PKG).strip() == "Success", "Cleanup failed")
        wait_offline(shell)
        if expected is not None and digest != expected:
            record("viewport_mismatch")
            raise ValueError("Viewport differed")
        expected = digest
        trials.append(trial)
        (output / "aggregates.json").write_text(json.dumps(trials, indent=2))
        if arm == "on" and not informative(trial["art"]):
            record("insufficient")
            raise ValueError("Insufficient component attribution")
        if len(trials) == 2 and unstable(*trials):
            record("perturbed_or_unstable", pairedOnMinusOffPct=[paired(*trials)])
            raise ValueError("First control pair was unstable")
    verdict = compare(trials)
    (output / "assessment.json").write_text(json.dumps(verdict, indent=2))
    require(verdict["status"] == "candidate_only", "No stable component hypothesis")


if __name__ == "__main__":
    try:
        run(sys.argv[1])
    except Exception:
        raise SystemExit("Synthetic sampling rejected; no raw diagnostics retained.") from None
