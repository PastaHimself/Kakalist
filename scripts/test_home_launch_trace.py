"""No device required. Exercise the real ordering, provenance, and measurement rejection paths."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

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
        self.starts = 0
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
        if args[:3] == ("shell", "pm", "path"):
            return "package:/data/app/" + args[-1] + "/base.apk"
        if args[:2] == ("shell", "env"):
            return "HOME_TOUCH_OK strokes=3 max_late_ms=7"
        if args[:2] == ("shell", "pidof"):
            return str(63 + self.starts)
        if args[:3] == ("shell", "am", "start"):
            self.starts += 1
            return "Status: ok\nTotalTime: 123"
        if args[:3] == ("shell", "cat", "/proc/uptime"):
            return str(len(self.calls) / 100) + " 0"
        if args == ("shell", "dumpsys", "gfxinfo", launch.PKG):
            return ("** Graphics info for pid 64 [" + launch.PKG + "] **\n"
                    "Total frames rendered: 35\nJanky frames: 2\n95th percentile: 92ms")
        return self.props.get(args[1:], "")

    def capture(self, *marks):
        with (patch.object(launch, "wait_for", side_effect=[(RECT, m) for m in marks]),
              patch.object(launch.time, "sleep"),
              patch.object(launch, "nofling", return_value={"first_scroll": {"anchors": END},
                                                            "repeat_scroll": {"anchors": END}})):
            launch.capture(self.command, self.out, self.bench)

    def test_trace_begins_before_stop_and_captures_both_passes(self):
        self.capture(TOP, END, TOP, TOP, TOP, END, END, END, TOP, TOP, TOP)
        data = json.loads((self.out / "window.json").read_text())
        sequence = [a[1] if a[0] == "shell" else a[0] for a in self.calls]
        self.assertLess(sequence.index("perfetto"), sequence.index("am"))
        self.assertEqual(123, data["launch_total_ms"])
        self.assertLess(data["am_return_ns"], data["rows_confirmed_by_ns"])
        self.assertLess(data["rows_confirmed_by_ns"], data["first"]["start_ns"])
        self.assertLess(data["first"]["end_ns"], data["repeat"]["start_ns"])
        self.assertEqual(data["first"]["start_anchors"], data["repeat"]["start_anchors"])
        self.assertEqual([3, 2], data["layout_hint"]["if_speed_dial"])
        self.assertEqual([2, 2], launch.layout_hint(900, 420)["if_speed_dial"])
        holds = [c for c in self.calls if c[1] == "env"]
        self.assertEqual([("3", "hold")] * 2, [c[-2:] for c in holds])
        self.assertTrue(data["matched_route"])
        self.assertTrue(data["early"]["advanced"])
        self.assertNotEqual(data["pid"], data["early"]["pid"])
        self.assertLess(data["repeat"]["end_ns"], data["early"]["launch_ns"])
        self.assertLess(data["early"]["swipe_command_end_ns"], data["early"]["rows_confirmed_by_ns"])
        index = max(i for i, c in enumerate(self.calls) if c[:3] == ("shell", "am", "start"))
        self.assertEqual(self.calls[index + 1], ("shell", "cat", "/proc/uptime"))
        self.assertEqual(self.calls[index + 2][1:3], ("input", "swipe"))
        self.assertIn("flush_period_ms:", launch.CONFIG)
        self.assertEqual(92, data["first"]["gfxinfo"]["p95_ms"])
        self.assertEqual(64, len(data["trace_sha256"]))
        self.assertLess(sequence.index("pull"), sequence.index("rm"))
        self.assertEqual(3, len(data["held_pairs"]))

    def test_unmatched_drag_and_swallowed_early_swipe_are_not_positive_evidence(self):
        off = ((7, 129, 249), END[1])
        self.capture(TOP, END, TOP, TOP, TOP, off, TOP, TOP, TOP, TOP, TOP)
        data = json.loads((self.out / "window.json").read_text())
        self.assertFalse(data["matched_route"])
        self.assertFalse(data["early"]["advanced"])

    def test_reject_driver_late_or_partial_and_ambiguous_apks(self):
        with self.assertRaisesRegex(ValueError, "single base"):
            launch.held_drag(lambda *args: "package:/a/base.apk\npackage:/b/base.apk", RECT)
        for marker in ("HOME_TOUCH_OK strokes=3 max_late_ms=61", "HOME_TOUCH_OK strokes=2 max_late_ms=7"):
            shell = lambda *args: marker if args[0] == "env" else self.command("shell", *args)
            with self.assertRaisesRegex(ValueError, "late"):
                launch.held_drag(shell, RECT)()

    def test_require_verified_compiler_change_and_same_isa(self):
        def status(mode):
            return f"[{launch.PKG}]\n path: /data/app/target/base.apk\n x86_64: [status={mode}] [reason=cmdline]"
        for fixture in ("", status("speed"), status("verify").replace("x86_64", "arm64")):
            shell = Mock(return_value=fixture)
            result = launch.compile_control(shell, "verify")
            self.assertNotIn("samples", result)
            shell.assert_called_once_with("pm", "art", "dump", launch.PKG)
        with patch.object(launch, "pairs", return_value=[1, 2, 3]) as measured:
            for after in ("verify", "speed"):
                shell = Mock(side_effect=[status("verify"), "", "Success", status(after), status("speed")])
                self.assertEqual("samples" in launch.compile_control(shell, "verify"), after == "speed")
            measured.assert_called_once()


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
