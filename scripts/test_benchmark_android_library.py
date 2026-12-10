import re
import unittest
from unittest.mock import patch

from benchmark_android_library import FIXTURE, METHOD, fixture_passed, sample

PKG = "example.kakalist"
COMPONENT = PKG + ".MainActivity"
ACTION = PKG + ".action.LIBRARY"


def transcript():
    lines = []
    for value in (1, 0):
        lines += ["INSTRUMENTATION_STATUS: class=" + FIXTURE, "INSTRUMENTATION_STATUS: test=" + METHOD,
                  f"INSTRUMENTATION_STATUS_CODE: {value}"]
    return "\n".join(lines + ["OK (1 test)", "INSTRUMENTATION_CODE: -1"])


class DisposableApp:
    def __init__(self):
        self.page = 0
        self.swipes = 0
        self.move = True
        self.frame_count = 73
        self.files = set()

    def __call__(self, *cmd):
        if cmd == ("am", "force-stop", PKG):
            return ""
        if cmd == ("am", "start", "-W", "-n", f"{PKG}/{COMPONENT}", "-a", ACTION):
            return "Status: ok\nTotalTime: 301\n"
        if cmd[:2] == ("uiautomator", "dump"):
            assert re.fullmatch(r"/data/local/tmp/kakalist-perf-[0-9a-f]{32}\.xml", cmd[2])
            self.files.add(cmd[2])
            return "UI hierchary dumped"
        if cmd[0] == "cat":
            assert cmd[1] in self.files
            labels = ("New playlist", "Browse saved offline sets", "Set 123456abcd · 48 tracks")
            root = f'<node package="{PKG}" scrollable="true" bounds="[10,80][310,380]">'
            if self.page < len(labels):
                root += f'<node package="{PKG}" text="{labels[self.page]}" bounds="[10,80][110,100]"/>'
            else:
                start = 1 + self.swipes * 2 if self.move else 1
                root += "".join(f'<node package="{PKG}" text="Track {n}" bounds="[11,82][155,108]"/>'
                                for n in range(start, start + 5))
            return "<hierarchy>" + root + "</node></hierarchy>"
        if cmd[:2] == ("rm", "-f"):
            self.files.remove(cmd[2])
            return ""
        if cmd[:2] == ("input", "tap"):
            self.page += 1
            return ""
        if cmd == ("dumpsys", "gfxinfo", PKG, "reset"):
            assert self.page == 3 and not self.swipes
            return ""
        if cmd[:2] == ("input", "swipe"):
            assert cmd == ("input", "swipe", "160", "305", "160", "155", "385")
            self.swipes += 1
            return ""
        if cmd == ("dumpsys", "gfxinfo", PKG):
            assert self.swipes == 3
            return (f"** Graphics info for pid 75 [{PKG}] **\nTotal frames rendered: {self.frame_count}"
                    "\nJanky frames: 2\n95th percentile: 21ms\n")
        raise AssertionError(cmd)


class LibraryInteractionTest(unittest.TestCase):
    def test_seed_transcript_must_prove_exact_clean_run(self):
        valid = transcript()
        fixture_passed(valid)
        for wrong in (valid.replace("CODE: 0", "CODE: -3"), valid.replace(METHOD, "other"),
                      valid.replace("OK (1 test)", "FAILURES!!!\nOK (1 test)"), valid + "\nOK (1 test)"):
            with self.assertRaises(ValueError):
                fixture_passed(wrong)

    @patch("time.sleep")
    def test_launch_three_real_command_swipes_and_check_new_rows(self, _sleep):
        fake = DisposableApp()
        result = sample(fake, PKG, COMPONENT, ACTION)
        self.assertEqual((result["library_launch_total_ms"], result["p95_ms"], result["last_after"]), (301, 21, 11))
        self.assertEqual((fake.swipes, len(fake.files)), (3, 0))

    @patch("time.sleep")
    def test_reject_stationary_list_and_insufficient_frames(self, _sleep):
        for frozen in (True, False):
            fake = DisposableApp()
            if frozen:
                fake.move = False
            else:
                fake.frame_count = 5
            with self.assertRaises(ValueError):
                sample(fake, PKG, COMPONENT, ACTION)
            self.assertFalse(fake.files)


if __name__ == "__main__":
    unittest.main()
