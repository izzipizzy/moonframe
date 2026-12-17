"""Check the real guest recordings and generated reports without an active VM."""
import csv
import json
import subprocess
import sys
import unittest
from xml.etree import ElementTree

from blocks import ARMS, order
from report import HERE, RAW, campaign, series, timing
from timeline import timeline


class Replay(unittest.TestCase):
    def test_reuse(self):
        previous = HERE.parent / "raw/startup-phases/stage.sha256"
        for line in previous.read_text().splitlines():
            digest, file = line.split()
            if file in ("gpui", "rune", "fixtures/click.luau", "measure.py", "run_native.py"):
                self.assertIn(digest, (RAW / "host.sha256").read_text())

    def test_orders(self):
        for block in range(5):
            self.assertEqual(order(block + 5), order(block)[::-1])
        for position in range(len(ARMS)):
            self.assertCountEqual([order(b)[position] for b in range(5)], ARMS)

    def test_guest_rows(self):
        for name, n, delay in [("now", 10, 0), ("later", 5, 1000)]:
            samples = series(name + ".jsonl", [order(b) for b in range(n)], delay)
            for arm in ARMS:
                for block, trace in samples[arm].items():
                    with self.subTest(series=name, arm=arm, block=block):
                        self.assertLessEqual(trace["built"], trace["first"])
                        self.assertLessEqual(trace.get("submit", 0), trace["first"])
                        self.assertEqual(trace["first_count"], 85)
                        self.assertEqual(trace["first_directed"], 85)
                        self.assertIsNotNone(trace["exact"])
                        self.assertLessEqual(trace["near"], trace["exact"])

    def test_observed_colors(self):
        for name, expected_jumps in [("now", 7), ("later", 0)]:
            jumps = 0
            for record in (RAW / (name + ".jsonl")).read_text().splitlines():
                row = json.loads(record)
                trace = timing(row)
                first = next(f for f in row["frames"][1:] if f[7])
                direct = trace["first"] == trace["exact"]
                if row["arm"] in ("gpui", "instant"):
                    self.assertTrue(direct)
                elif direct:
                    jumps += 1
                    self.assertEqual(trace["submissions"], 3)
                self.assertEqual(first[1:7], [0, 0, 255, 255, 0, 0] if direct
                                 else [254, 254, 27, 27, 253, 253])
            self.assertEqual(jumps, expected_jumps)

    def test_reject_truncation(self):
        row = json.loads((RAW / "pilot.jsonl").read_text().splitlines()[0])
        timing(row)
        row["frames"] = row["frames"][:2]
        with self.assertRaises(ValueError):
            timing(row)

    def test_archive_caller(self):
        code = r"""
import csv, runpy, sys
before = sys.path.copy()
report = runpy.run_path(sys.argv[1])
csv.writer(sys.stdout, lineterminator="\n").writerows(report["campaign"]())
if sys.path != before:
    raise RuntimeError("report changed sys.path")
"""
        rows = subprocess.check_output(
            [sys.executable, "-I", "-B", "-c", code, str(HERE / "report.py")],
            cwd=HERE.parent,
        )
        self.assertEqual(rows, (HERE / "summary.csv").read_bytes().split(b"\n", 1)[1])

    def test_reports(self):
        with (HERE / "summary.csv").open() as file:
            self.assertEqual(list(csv.reader(file))[1:], [list(map(str, row)) for row in campaign()])
        figure = (HERE / "timeline.svg").read_text()
        ElementTree.fromstring(figure)
        self.assertEqual(figure, "\n".join(timeline()) + "\n")


if __name__ == "__main__":
    unittest.main()
