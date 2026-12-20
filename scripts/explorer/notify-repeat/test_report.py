"""Exercise both clocks and the rules for incomplete view diagnostics."""
from pathlib import Path
import runpy
import unittest

report = runpy.run_path(str(Path(__file__).with_name("report.py")))
RAW = report["RAW"]


class TestRepeat(unittest.TestCase):
    def test_rebuild(self):
        self.assertEqual(report["rebuild"](), (RAW / "windows.csv").read_text())

    def test_same_binary_control(self):
        self.assertEqual(report["rebuild"](True), (report["SAME"] / "windows.csv").read_text())

    def test_partial_trace_keeps_native_checks(self):
        batch, _, pair = next(report["launches"](RAW))
        event = pair["after"]
        row, _, _ = report["analyze"](batch, event)
        self.assertTrue(row["missing"])
        self.assertEqual(row["linked"], "")
        event["clicks"][int(row["missing"])-1][0][5] = 0
        with self.assertRaises(AssertionError):
            report["analyze"](batch, event)

    def test_matching_does_not_add_frames(self):
        for batch, _, pair in report["launches"](RAW):
            rows = list(report["compare"](batch, pair))
            for row in rows:
                self.assertLessEqual(row["matched"], row["between"])
                self.assertLessEqual(row["between"], row["post_to_post"])
            pair["after"]["ready"][0] += 1
            with self.assertRaisesRegex(ValueError, "timebases"):
                list(report["compare"](batch, pair))


if __name__ == "__main__":
    unittest.main()
