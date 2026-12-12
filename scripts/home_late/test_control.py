"""Synthetic status/event regressions; no device, network or app required."""
import base64
import unittest

from control import ORDER, TEST, check_pairs, check_report, result, checked_result, fixture_failure


TITLE = """Kakalist #8 probe v3, API 35, 60Hz, ms, savedActivity=false
splash=420 home=470 shelf=6570 end=8570
initial loading/restoring/error/content=true/true/false/false
nonFirst n=340 over=8/340
postShelf=2 crossShelf=1 paintAtOrAfter=2
frame@start total/delay/input/anim/layout/draw/gpu
peak@6405 300/20/0/1/278/1/0
delayOverlap=5 unattributed=15 outside=0
wholeOverlap=205 unattributed=95 outside=0
atShelf=same as peak
spans@400+8170 firstAt:n/peakWall/cpuSameSpan@peakAt (nested): root=411:4/8/2@411 cacheSet=6401:1/1/1@6401 miss=6402:1/5/5@6402 paint=425:380/6/3@6601(-316) cut=0 lost=0
lostCallbacks=0 invalid=0 overflow=0 · overlap only, off-CPU cause unknown"""
DIGEST = "1" * 64


def wire(mode="late", count=96, digest=DIGEST, text=TITLE, release=6400):
    header = f"INSTRUMENTATION_STATUS: class={TEST}\nINSTRUMENTATION_STATUS: test=isolated\n"
    return (header + "INSTRUMENTATION_STATUS_CODE: 1\n"
            f"INSTRUMENTATION_STATUS: late_home={mode}|{count}|900|{release}|{digest}|"
            + base64.b64encode(text.encode()).decode()
            + "\nINSTRUMENTATION_STATUS_CODE: 2\n" + header
            + "INSTRUMENTATION_STATUS_CODE: 0\nOK (1 test)\nINSTRUMENTATION_CODE: -1\n")


class Control(unittest.TestCase):
    def test_valid_alias_early_and_late(self):
        item = result(wire().replace("\n", "\r\n"), "late", 96)
        self.assertEqual(item["report"], TITLE)
        check_report("late", 900, 6400, DIGEST, TITLE)
        check_report("immediate", 900, 920, DIGEST, TITLE)

    def test_valid_non_crossing(self):
        near = TITLE.replace("crossShelf=1", "crossShelf=0").replace("atShelf=", "nearestNotCrossing=")
        check_report("late", 900, 6400, DIGEST, near)
        with self.assertRaises(ValueError):
            check_report("late", 900, 6400, DIGEST, near.replace("crossShelf=0", "crossShelf=1"))

    def test_no_incomplete_frames_or_guesses(self):
        for token in ("#8 probe v3", "API 35", "savedActivity=false", "true/true/false/false",
                      "paint=", "root=", "cacheSet=", "miss=", "atShelf=", "cut=0", "lost=0"):
            with self.subTest(token=token), self.assertRaises(ValueError):
                check_report("late", 900, 6400, DIGEST, TITLE.replace(token, "?"))
        for old, new in (("postShelf=2", "postShelf=0"), ("paintAtOrAfter=2", "paintAtOrAfter=0"),
                         ("outside=0", "outside=9"), ("unattributed", "unknown"), ("wholeOverlap=205", "wholeOverlap=na"),
                         ("over=8/340", "over=8/330"), ("lostCallbacks=0", "lostCallbacks=2"),
                         ("invalid=0", "invalid=1"), ("overflow=0", "overflow=0 partial"),
                         ("end=8570", "end=7970"), ("cacheSet=6401", "cacheSet=6399")):
            with self.subTest(old=old), self.assertRaises(ValueError):
                check_report("late", 900, 6400, DIGEST, TITLE.replace(old, new))
        for mode, release in (("late", 6399), ("immediate", 6400)):
            with self.assertRaises(ValueError):
                check_report(mode, 900, release, DIGEST, TITLE)

    def test_timeout_and_recreate(self):
        timeout = (TITLE.split("nonFirst")[0].replace("shelf=6570 end=8570", "shelf=na end=20000")
                   + "postShelf=na crossShelf=na paintAtOrAfter=na\noverflow=0 partial · overlap only")
        check_report("timeout", 900, -1, "-", timeout)
        with self.assertRaises(ValueError):
            check_report("timeout", 900, -1, "-", timeout + " cacheSet=1300")
        item = result(wire("recreate", 96, "-", "", -1), "recreate", 96)
        self.assertEqual(item["report"], "")
        check_report("recreate", 900, -1, "-", "")
        with self.assertRaises(ValueError):
            check_report("recreate", 900, -1, "-", TITLE)

    def test_reject_ambiguous_or_failed_instrumentation(self):
        ok = wire()
        for bad in (ok + ok, wire(count=288), wire(mode="immediate"), ok.replace("OK (1", "OK (0"),
                    ok.replace("_CODE: 2", "_CODE: 1"), ok.replace("_CODE: 0", "_CODE: -2"),
                    ok.replace("late_home=", "wrong="), ok.replace(TEST, "Other")):
            with self.assertRaises(ValueError):
                result(bad, "late", 96)

    def test_selective_stage_reporting(self):
        for location, stage in (("104", "canonical_seed"), ("117", "temporary_profile"),
                                ("129", "resolved_locale"), ("192", "activity"),
                                ("195", "skeleton"), ("213", "paint"), ("229", "recreate"),
                                ("247", "shelf"), ("262", "visible"), ("270", "summary"),
                                ("293", "teardown"), ("8899", "unknown")):
            raw = ("INSTRUMENTATION_STATUS: stack=java.lang.IllegalStateException: PRIVATE_MARKER\n"
                   f"at {TEST}.isolated(LateHomeControl.kt:{location})\n"
                   "INSTRUMENTATION_STATUS_CODE: -2\nFAILURES!!!\n")
            self.assertEqual(fixture_failure(raw), "test_failure/" + stage + "/IllegalStateException")
            with self.assertRaises(ValueError) as raised:
                checked_result(raw, "late", 96)
            self.assertNotIn("PRIVATE_MARKER", str(raised.exception))

    def test_no_loss_of_failure_gate(self):
        self.assertIn("/cache_read_mismatch/", fixture_failure("Cache read mismatch"))
        for raw, category in ((wire().replace("late_home=", "wrong="), "bad_receipt"),
                              ("INSTRUMENTATION_STATUS_CODE: -4\n", "skipped"),
                              ("INSTRUMENTATION_RESULT: shortMsg=REDACT_ME", "runner_failure"),
                              ("INSTRUMENTATION_STATUS_CODE: 1\nINSTRUMENTATION_STATUS_CODE: 0\n"
                               "OK (1 test)\n", "missing_receipt"), ("", "unknown_runner")):
            self.assertEqual(fixture_failure(raw).split("/")[0], category)
            with self.assertRaises(ValueError):
                checked_result(raw, "late", 96)
        self.assertEqual(checked_result(wire(), "late", 96), result(wire(), "late", 96))

    def test_no_mixed_or_missing_pairs(self):
        rows = [dict(mode=name, size=n, digest=str(n)) for name, n in ORDER]
        check_pairs(rows)
        with self.assertRaises(ValueError):
            check_pairs(rows[:-1])
        rows[0]["digest"] = "different"
        with self.assertRaises(ValueError):
            check_pairs(rows)


if __name__ == "__main__":
    unittest.main()
