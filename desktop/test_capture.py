"""Input errors must return before building or opening a GPUI window."""
from contextlib import redirect_stderr
import io
from pathlib import Path
import tempfile
import unittest

import capture


class CaptureTests(unittest.TestCase):
    def test_validate_before_launch(self):
        with tempfile.TemporaryDirectory() as folder:
            png = Path(folder) / "test.png"
            track = Path(folder) / "demo.wav"
            track.touch()
            args = ["--page", "practice", "--track", str(track)]
            for invalid in (["--cue", "1"], ["--track", str(track)],
                            args + ["--cue", "nan"], args + ["--cue", "-1"]):
                with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()):
                    capture.options([str(png), *invalid])
            self.assertEqual(capture.options([str(png), *args, "--cue", "0"]).cue, 0)
            pair = ["--page", "match", "--track", str(track)]
            for invalid in (pair, pair + ["--reference", str(track), "--cue", "1"],
                            args + ["--reference", str(track)]):
                with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()):
                    capture.options([str(png), *invalid])
            self.assertEqual(capture.options([str(png), *pair, "--reference", str(track)]).reference, track)
            preset = Path(folder) / "preset.json"
            board = ["--preset", str(preset), "--page", "board"]
            with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()):
                capture.options([str(png), *board])
            preset.touch()
            self.assertEqual(capture.options([str(png), *board]).preset, preset)
            with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()):
                capture.options([str(png), "--preset", str(preset)])
            png.touch()
            with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()):
                capture.options([str(png)])

    def test_source_drift_fails_before_rendering(self):
        for source in ("missing", "twice twice"):
            with self.assertRaises(ValueError):
                capture.replace(source, "twice", None, "once")
