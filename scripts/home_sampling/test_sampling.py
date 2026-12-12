"""Pure receipts only. No Android, ADB, files, shell, or profiling."""
import json
from pathlib import Path
import sys
import unittest

from sampling import ORDER, compare, informative, receipt, rejection, unstable

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "home_late"))
from test_control import wire, TITLE

TEXT = TITLE.replace("4/8/2@411", "4/121/110@6430")
TOKEN = "v3;n=12;gapUs=20000;spanUs=120000;specific=5;framework=10;owner=chip:3,song:2,other:7;engine=text:10,other:2"


def status(arm, token=TOKEN, text=TEXT):
    return wire(text=text).replace("\nINSTRUMENTATION_STATUS_CODE: 2",
                                   "|" + ("control" if arm == "off" else token) +
                                   "\nINSTRUMENTATION_STATUS_CODE: 2")


def trials():
    return [receipt(status(arm), arm)[1] for arm in ORDER]


class Sampling(unittest.TestCase):
    def test_scoped_components(self):
        cases = trials()
        self.assertEqual(compare(cases)["repeatedComponents"], ["chip", "song"])
        self.assertEqual(cases[1]["releaseToShelfMs"], 170)
        self.assertEqual(cases[1]["rootWallMs"], 121)
        self.assertNotIn("art", cases[0])
        for private in ["Kakalist", "digest", "late_home", "Activity", "shelf=", "com.metrolist"]:
            self.assertNotIn(private, json.dumps(cases))

    def test_reject_unsafe_or_malformed(self):
        for before, after in (("chip:3", "chip:2"), ("chip:3", "private:3"),
                              ("text:10", "song:10"), ("framework=10", "framework=11"),
                              ("chip:3", "song:3"), ("v3", "v4"), ("spanUs=120000", "spanUs=119000"),
                              ("gapUs=20000", "gapUs=1000"), ("gapUs=20000", "gapUs=190000"), ("v3", "control"),
                              ("song:2", "song:2|raw"), ("song:2", "song:2;env=bad")):
            with self.subTest(after=after), self.assertRaises(ValueError):
                receipt(status("on", TOKEN.replace(before, after)), "on")

    def test_channels_distinct(self):
        for arm in ORDER[:2]:
            bad = status("off" if arm == "on" else "on")
            for transcript in (bad, wire(text=TEXT), status(arm) * 2,
                               status(arm).replace("OK (1", "OK (0")):
                with self.assertRaises(ValueError):
                    receipt(transcript, arm)

    def test_keep_original_coverage_and_time_gates(self):
        for bad in (TEXT.replace("postShelf=2", "postShelf=0"), TEXT.replace("cut=0", "cut=3"),
                    TEXT.replace("cacheSet=", "primarySet="), TEXT.replace("lostCallbacks=0", "lostCallbacks=1"),
                    TEXT.replace("@6430", "@6200"), TEXT.replace("@6430", "@6460"),
                    TEXT.replace("/110@", "/150@"), TEXT.replace("overflow=0", "overflow=10")):
            with self.assertRaises(ValueError):
                receipt(status("on", text=bad), "on")

    def test_reject_sparse_or_disjoint(self):
        t = trials()
        self.assertFalse(informative(receipt(status("on", TOKEN.replace("gapUs=20000", "gapUs=50000")), "on")[1]["art"]))
        t[2] = receipt(status("on", TOKEN.replace("chip:", "grid:").replace("song:", "header:")), "on")[1]
        self.assertEqual(compare(t)["status"], "no_repeated_component")
        t[1]["art"]["changes"] = 0
        self.assertEqual(compare(t)["status"], "insufficient")

    def test_failure_labels_are_closed(self):
        for raw, expected in (("ArtStacks.kt:77", "unsupported_art_trace"),
                              ("HomeSampler.kt:1", "sampling_or_timing_guard"),
                              ("late_home=", "coverage_or_receipt_guard"),
                              ("unknown", "runner_or_fixture_failure")):
            self.assertEqual(rejection(raw + " privateName"), expected)

    def test_perturbation_uses_exact_ratio(self):
        off = trials()[0]
        off["rootWallMs"] = 1999
        self.assertTrue(unstable(off, dict(off, rootWallMs=1499)))
        self.assertFalse(unstable(off, dict(off, rootWallMs=1500)))

    def test_paired_perturbation(self):
        for key in ["rootWallMs", "rootCpuMs", "releaseToShelfMs"]:
            t = trials()
            t[1][key] *= 2
            result = compare(t)
            self.assertEqual(result["status"], "perturbed_or_unstable")
            self.assertEqual(result["pairedOnMinusOffPct"][0][key], 100)
            self.assertFalse(result["repeatedComponents"])
        with self.assertRaises(ValueError):
            compare(t[:3])


if __name__ == "__main__":
    unittest.main()
