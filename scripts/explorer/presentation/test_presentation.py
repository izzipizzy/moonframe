"""Recheck actual guest captures, including damaged copies."""

import csv
from io import StringIO
import json
from pathlib import Path
from unittest import TestCase

from analyze import report, summarize

RAW = Path(__file__).resolve().parents[1] / "raw" / "live"


class Presentation(TestCase):
    def setUp(self):
        self.paths = sorted(RAW.glob("presentation-*.jsonl"))
        self.assertTrue(self.paths)
        self.rows = [json.loads(line) for line in self.paths[0].read_text().splitlines()]

    def test_profiles_reproduce_and_deltas_match(self):
        for path in self.paths:
            with self.subTest(path=path):
                stream = StringIO()
                report(path, stream)
                self.assertEqual(stream.getvalue(), path.with_suffix(".csv").read_text())
                stats = {(r["host"], r["metric"], r["arm"]): r
                         for r in csv.DictReader(stream.getvalue().splitlines())}
                for host in ("gpui", "rune"):
                    for metric in ("startup_us", "first_us", "warm_us", "interrupt", "package"):
                        off, on, delta = [stats[host, metric, arm]
                                          for arm in ("read", "inspect", "inspect_minus_read")]
                        self.assertEqual(int(on["total"]) - int(off["total"]), int(delta["total"]))
                        self.assertEqual(int(delta["n"]), 20 if metric == "warm_us" else 4)

    def test_invalid_trial(self):
        first = self.rows[0]
        for field, value in (
            ("host", "rune"), ("inspection", True), ("sha256", "a" * 64),
            ("pid", self.rows[1]["pid"]), ("interrupt", [2, 1]),
            ("package", [-1, 0]), ("visible_us", first["start_us"]),
            ("idle_end_us", first["idle_start_us"] + 1), ("x", 1280), ("y", first["y"] + 8),
            ("clicks_us", first["clicks_us"][1:]),
            ("clicks_us", first["clicks_us"][::-1]),
        ):
            with self.subTest(field=field), self.assertRaises(ValueError):
                list(summarize([{**first, field: value}, *self.rows[1:]]))

    def test_missing_or_reordered_run(self):
        with self.assertRaises(ValueError):
            list(summarize(self.rows[:-1]))
        with self.assertRaises(ValueError):
            list(summarize([self.rows[1], self.rows[0], *self.rows[2:]]))
