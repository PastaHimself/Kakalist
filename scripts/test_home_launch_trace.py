"""No device required. Exercise the real ordering, provenance, and measurement rejection paths."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from home_trace import launch

RECT = (0, 0, 1080, 1800)
TOP = ((1, 200, 320), (2, 321, 441))
END = ((7, 120, 240), (8, 241, 361))


class HomeLaunchTrace(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.out = Path(tmp.name) / "trace"
        self.bench = Path(tmp.name) / "bench.json"
        self.bench.write_text(json.dumps({"build": "source=" + launch.SOURCE + ";test", "samples": [{}, {}, {}]}))
        self.calls = []
        self.props = {
            ("getprop", "ro.kernel.qemu"): "1",
            ("getprop", "ro.build.version.sdk"): "35",
            ("settings", "get", "global", "airplane_mode_on"): "1",
            ("settings", "get", "global", "wifi_on"): "0",
            ("cmd", "package", "list", "instrumentation"):
                "instrumentation:app.test/runner (target=" + launch.PKG + ")",
            ("pidof", launch.PKG): "64",
            ("wm", "density"): "Physical density: 420",
        }

    def command(self, *args, stdin=None):
        self.calls.append(args)
        if args[0] == "pull":
            Path(args[-1]).write_bytes(b"fixture" * 2048)
        if args[:3] == ("shell", "am", "start"):
            return "Status: ok\nTotalTime: 123"
        if args[:3] == ("shell", "cat", "/proc/uptime"):
            return str(len(self.calls) / 100) + " 0"
        if args == ("shell", "dumpsys", "gfxinfo", launch.PKG):
            return ("** Graphics info for pid 64 [" + launch.PKG + "] **\n"
                    "Total frames rendered: 35\nJanky frames: 2\n95th percentile: 92ms")
        return self.props.get(args[1:], "")

    def capture(self, *marks):
        with patch.object(launch, "wait_for", side_effect=[(RECT, m) for m in marks]), patch.object(launch.time, "sleep"):
            launch.capture(self.command, self.out, self.bench)

    def test_trace_begins_before_stop_and_captures_both_passes(self):
        self.capture(TOP, END, TOP, TOP, TOP, END)
        data = json.loads((self.out / "window.json").read_text())
        sequence = [a[1] for a in self.calls]
        self.assertLess(sequence.index("perfetto"), sequence.index("am"))
        self.assertEqual(123, data["launch_total_ms"])
        self.assertLess(data["am_return_ns"], data["rows_confirmed_by_ns"])
        self.assertLess(data["rows_confirmed_by_ns"], data["first"]["start_ns"])
        self.assertLess(data["first"]["end_ns"], data["repeat"]["start_ns"])
        self.assertEqual(data["first"]["start_anchors"], data["repeat"]["start_anchors"])
        self.assertEqual([3, 2], data["layout_hint"]["if_speed_dial"])
        self.assertEqual([2, 2], launch.layout_hint(900, 420)["if_speed_dial"])
        self.assertEqual(3, len(data["repeat"]["gestures_ns"]))
        self.assertEqual(92, data["first"]["gfxinfo"]["p95_ms"])
        self.assertEqual(64, len(data["trace_sha256"]))
        self.assertEqual("rm", sequence[-1])

    def test_rejects_unverified_targets_before_trace_or_launch(self):
        for key in (("getprop", "ro.kernel.qemu"), ("settings", "get", "global", "airplane_mode_on"),
                    ("settings", "get", "global", "wifi_on")):
            with patch.dict(self.props, {key: "1" if key[-1] == "wifi_on" else "0"}):
                with self.assertRaises(ValueError):
                    self.capture()
        self.bench.write_text('{"build":"wrong","samples":[]}')
        with self.assertRaises(ValueError):
            self.capture()
        self.assertFalse(any(c[1] in ("am", "perfetto", "input") for c in self.calls))

    def test_rejects_static_list_and_changed_revisit(self):
        with self.assertRaisesRegex(ValueError, "advance"):
            self.capture(TOP, TOP)
        with self.assertRaisesRegex(ValueError, "Unmatched top"):
            self.capture(TOP, END, TOP, TOP, ((1, 240, 360), (2, 361, 481)))
        self.assertFalse(self.out.exists())
