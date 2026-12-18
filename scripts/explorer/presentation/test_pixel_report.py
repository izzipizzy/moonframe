"""Check the guest study against recorded transitions and damaged copies."""

from io import StringIO
import json
from pathlib import Path
from unittest import TestCase

from pixel_report import PICK_ORDER, crossing, report, runs

RAW = Path(__file__).resolve().parents[1] / "raw" / "live"


def load(name):
    return [json.loads(line) for line in (RAW / f"{name}.jsonl").read_text().splitlines()]


class FirstPixel(TestCase):
    def test_reports_reproduce(self):
        for name, pick in (("first-pixel", False), ("first-pixel-active", True)):
            with self.subTest(name=name):
                out = StringIO()
                report(RAW / f"{name}.jsonl", out, pick)
                self.assertEqual(out.getvalue(), (RAW / f"{name}.csv").read_text())

    def test_first_color_is_distinct_from_threshold(self):
        data = runs(load("first-pixel"))
        for arm, clicks in data.items():
            for row in clicks.values():
                self.assertEqual(row["first"], row["broad"])
                self.assertEqual(row["tail"], row["threshold"] - row["first"])
                self.assertEqual(row["tail"] == 0, arm in {"gpui", "instant"})

    def test_missing_or_crossed_observations(self):
        rows = load("first-pixel")
        with self.assertRaises(ValueError):
            runs(rows[:-1])
        for key, value in [("instant", True), ("host", "rune"), ("x", 639),
                           ("sha256", "f" * 64), ("pid", rows[1]["pid"])]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                runs([{**rows[0], key: value}, *rows[1:]])
        trace = rows[1]["traces"][0]
        frames = trace["frames"]
        for corrupt in (frames[1:], frames[:-5], frames[:2] + frames[1:],
                        [frames[0], [*frames[1][:7], 86, 0], *frames[2:]]):
            with self.assertRaises(ValueError):
                crossing({**trace, "frames": corrupt}, True)
        with self.assertRaises(ValueError):
            crossing(trace, False)

    def test_activity_must_match_the_arm(self):
        rows = load("first-pixel-active")
        samples = runs(rows, PICK_ORDER)
        for block, arms in enumerate(PICK_ORDER):
            for offset, arm in enumerate(arms):
                if not arm.endswith("_active"):
                    continue
                for i, trace in enumerate(rows[block * len(arms) + offset]["traces"]):
                    self.assertFalse(any(req[3] for req in trace["requests"]))
                    self.assertLess(trace["requests"][0][2] - trace["post"],
                                    samples[arm][block, i]["first"])
        rows[1]["traces"][0]["requests"].pop()
        with self.assertRaises(ValueError):
            runs(rows, PICK_ORDER)
