"""PR 9 only. Separate nondebug fixture: no account, release key, private phone or provider."""
import json
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from benchmark_android_library import wait_for
from editorial_view import frame
from entrypoint import entry
from home_ab.nofling import anchor, matching, process_id, restore_in_place
from offline import wait_offline
from profile_android_interaction import adb, field, frame_summary
from verify import PKG


def material_top(nodes):
    labels = {n.get(k) for n in nodes if n.get("visible-to-user") != "false"
              for k in ("text", "content-desc")}
    if not {"Kakalist", "Home", "Bench chip 0, chip"}.issubset(labels):
        return None
    return vertical(nodes, require_top=True)


def vertical(nodes, require_top=False):
    rail = frame(nodes)
    marks = anchor(nodes)
    if not rail or not rail[1] or not marks or rail[0] != marks[0]:
        return None
    if sorted(set(n for n, _, _ in marks[1])) != rail[1]:
        return None
    if require_top and (rail[1][0] != 1 or rail[1][-1] >= 96):
        return None
    return marks


def pair(shell):
    shell("am", "force-stop", PKG)
    status = shell("am", "start", "-W", "-n", PKG + "/com.metrolist.android.MainActivity",
                   "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER")
    if not re.search(r"^Status:\s*ok\s*$", status, re.M):
        raise ValueError("Material Home not launched")
    rect, top = wait_for(shell, PKG, material_top)
    pid = process_id(shell, PKG)
    x, y, xx, yy = rect
    xmid = str((x + xx) // 2)
    high, low = str(y + (yy - y) // 8), str(y + 7 * (yy - y) // 8)

    def counters():
        return frame_summary(shell("dumpsys", "gfxinfo", PKG), PKG)

    startup = counters()

    def read():
        box, rows = wait_for(shell, PKG, vertical)
        if box != rect or process_id(shell, PKG) != pid:
            raise ValueError("Benchmark viewport or process changed")
        return rows

    def scroll():
        shell("dumpsys", "gfxinfo", PKG, "reset")
        # No debug APK or test driver installed here. Compare only matching endpoints.
        shell("input", "swipe", xmid, low, xmid, high, "1600")
        time.sleep(.4)
        counts = counters()
        end = read()
        if end[0][0] <= top[0][0] or end[-1][0] <= top[-1][0]:
            raise ValueError("No verified vertical traversal")
        if counts["total_frames"] < 10 or "p95_ms" not in counts:
            raise ValueError("No frame evidence")
        return end, counts

    first, a = scroll()
    restore_in_place(shell, PKG, pid, rect, top, read)
    repeat, b = scroll()
    matched = matching(first, repeat)
    result = dict(launch_ms=field(status, "TotalTime"), launch_through_row_check=startup,
                  top=top, first_end=first, repeat_end=repeat, matched=matched)
    if matched:
        result.update(first=a, repeat=b)
    return result


def main():
    if (os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("HOME_LAUNCH_PROBE") != "true"
            or os.getenv("GITHUB_REPOSITORY") != "PastaHimself/Kakalist"
            or os.getenv("GITHUB_HEAD_REF") != "probe/home-cold-1c8951f"):
        raise ValueError("Requires the scoped diagnostic PR")

    def shell(*args):
        return adb("emulator-5554", *args)

    if shell("getprop", "ro.build.version.sdk").strip() != "35" or not any(
            shell("getprop", key).strip() == "1" for key in ("ro.kernel.qemu", "ro.boot.qemu")):
        raise ValueError("Disposable API35 emulator only")
    wait_offline(shell)
    entry(shell)
    wait_for(shell, PKG, lambda ns: next((True for n in ns if n.get("text", "").startswith("Ready.")), None))
    print("Nondebug isolated R8 benchmark; ephemeral QA signer, no INTERNET, generated metadata only. "
          "Each process launches after fixture setup. Gestures after visible rows; not a debug A/B.", flush=True)
    for i in range(3):
        print("PINNED_HOME", i, json.dumps(pair(shell)), flush=True)


if __name__ == "__main__":
    main()
