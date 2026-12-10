import unittest
from unittest.mock import patch

from profile_android_interaction import field, frame_summary, main

PKG = "example.kakalist"
MAIN = """** Graphics info for pid 328 [example.kakalist] **
Total frames rendered: 200
Janky frames: 12 (6.00%)
50th percentile: 6ms
95th percentile: 30ms
"""
SERVICE = """** Graphics info for pid 111 [example.kakalist:service] **
Total frames rendered: 1
Janky frames: 1 (100.00%)
"""


class AndroidProfileTest(unittest.TestCase):
    def test_selects_main_process_only(self):
        for report in (MAIN + SERVICE, SERVICE + MAIN):
            self.assertEqual(frame_summary(report, PKG), {
                "total_frames": 200, "janky_frames": 12, "janky_percent": 6.0,
                "p50_ms": 6, "p95_ms": 30,
            })

    def test_does_not_invent_zero_results(self):
        for report in (SERVICE, MAIN + MAIN, MAIN.replace("200", "0"), MAIN.replace("12 (", "205 (")):
            with self.assertRaises(ValueError):
                frame_summary(report, PKG)
        with self.assertRaises(ValueError):
            field("Status: ok", "TotalTime")

    def test_repeated_cold_starts_with_explicit_opt_in(self):
        args = ["profile", "--package", PKG, "startup", "--activity", PKG + ".MainActivity",
                "--allow-force-stop", "--runs", "3"]
        with patch("sys.argv", args), patch("profile_android_interaction.adb") as adb, \
                patch("time.sleep"), patch("builtins.print") as show:
            adb.side_effect = ["package:app.apk", "24", "", "Status: ok\nTotalTime: 183",
                               "", "Status: ok\nTotalTime: 220", "", "Status: ok\nTotalTime: 165"]
            main()
            self.assertEqual(sum(call.args[1:3] == ("am", "force-stop") for call in adb.call_args_list), 3)
            self.assertIn('"median_ms": 183', show.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
