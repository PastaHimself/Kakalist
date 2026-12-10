import unittest
import xml.etree.ElementTree as ET
from unittest.mock import patch
from benchmark_android_home import viewport, sample

class HomePerf(unittest.TestCase):
    def test_window_dump_transition_retries_instead_of_failing(self):
        import subprocess
        import benchmark_android_library as lib
        root=ET.fromstring('<hierarchy><node package="example.debug"/></hierarchy>')
        with patch.object(lib,"tree",side_effect=[subprocess.CalledProcessError(1,"cat"),root]), patch.object(lib.time,"sleep"):
            self.assertEqual(lib.wait_for(None,"example.debug",len),1)

    def test_only_visible_fixture_rows_count(self):
        root=ET.fromstring('<node scrollable="true" bounds="[0,0][100,300]"><node text="Bench track 002" bounds="[0,0][50,20]"/><node content-desc="Bench track 003, play" bounds="[0,21][70,40]"/><node text="Bench track 096" bounds="[0,301][50,340]"/></node>')
        self.assertEqual(viewport([root]), ((0,0,100,300),2,3))
        self.assertIsNone(viewport([ET.fromstring('<node scrollable="true" bounds="[0,0][100,300]"/>')]))

    def run_sample(self, ranges):
        shell=lambda *cmd: "Status: ok\nTotalTime: 123" if cmd[:2]==("am","start") else ""
        with patch("benchmark_android_home.wait_for", side_effect=[((0,0,100,300),*r) for r in ranges]), patch("benchmark_android_home.time.sleep"), patch("benchmark_android_home.frame_summary",return_value={"total_frames":30,"p95_ms":16}):
            return sample(shell,"synthetic.pkg")

    def test_separate_launch_first_and_warm(self):
        r=self.run_sample([(1,4),(7,10),(1,4),(7,10)])
        self.assertEqual((123,30,30),(r["launch_total_ms"],r["first_scroll"]["total_frames"],r["repeat_scroll"]["total_frames"]))

    def test_reject_static_home(self):
        with self.assertRaisesRegex(ValueError,"visibly advance"):
            self.run_sample([(1,4),(1,4)])
