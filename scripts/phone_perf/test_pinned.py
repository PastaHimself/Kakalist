import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import pinned
from scoped_crash import classify
from test_scoped_crash import event

RECT = (0, 0, 1080, 1668)
TOP = ((1, 200, 220), (2, 300, 320))
END = ((4, 33, 54), (5, 177, 198))


class Pinned(unittest.TestCase):
    def test_require_exact_visible_masthead_chip_and_vertical_evidence(self):
        def match(labels):
            root = ET.fromstring('<node scrollable="true" bounds="[0,0][1080,1668]">'
                                 + ''.join(f'<node text="{item}" bounds="[30,90][300,120]"/>' for item in labels)
                                 + '</node>')
            return pinned.material_top(list(root.iter("node")))
        labels = ["Kakalist", "Home", "Bench chip 0, chip", "Bench track 001"]
        self.assertIsNotNone(match(labels))
        for missing in labels:
            self.assertIsNone(match([item for item in labels if item != missing]))

    def run_pair(self, last):
        def shell(*a):
            if a[:2] == ("am", "start"):
                return "Status: ok\nTotalTime: 123"
            if a[0] == "pidof":
                return "72"
            if a[:2] == ("dumpsys", "gfxinfo"):
                return ("** Graphics info for pid 72 [" + pinned.PKG + "] **\n"
                        "Total frames rendered: 35\nJanky frames: 2\n95th percentile: 92ms")
            return ""
        with (patch.object(pinned, "wait_for", side_effect=[(RECT, m) for m in (TOP, END, TOP, TOP, last)]),
              patch.object(pinned.time, "sleep")):
            return pinned.pair(shell)

    def test_keep_only_matched_gestures(self):
        self.assertEqual(self.run_pair(END)["first"]["p95_ms"], 92)
        self.assertNotIn("first", self.run_pair(((4, 42, 63), END[1])))
        with self.assertRaisesRegex(ValueError, "vertical"):
            self.run_pair(TOP)

    def test_private_security_detail_not_exposed(self):
        raw = event(111, pinned.PKG).replace("private text", "Missing INTERNET permission private-secret")
        raw += "\n12-10 14:02:21.000  111  220 E AndroidRuntime:     at java.net.Inet6Address.getByName(Source:1)"
        result = classify(raw, [])
        self.assertEqual(result["security_indicators"], ["internet-permission", "dns"])
        self.assertNotIn("private-secret", repr(result))
        self.assertNotIn("security_indicators", classify(raw.replace(pinned.PKG, "other"), []))

    def test_refuse_non_hosted(self):
        with patch.dict(os.environ, {}, clear=True), patch.object(pinned, "adb") as adb:
            with self.assertRaisesRegex(ValueError, "scoped"):
                pinned.main()
            adb.assert_not_called()
