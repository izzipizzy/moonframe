"""Real guest recordings only. No live guest, Rust compiler or UI required."""
import csv
import runpy
import sys
import unittest

from report import ARMS, HERE, PAIRS, RAW, blocks, records, validate


class Replay(unittest.TestCase):
    def test_restaged_inputs(self):
        host = (RAW / "host.sha256").read_text()
        for line in (RAW.parent / "startup-phases/stage.sha256").read_text().splitlines():
            digest, file = line.split()
            if file in ("gpui", "rune", "measure.py", "run_native.py", "fixtures/click.luau"):
                self.assertIn(digest, host)
        for line in (RAW.parent / "first-click/host.sha256").read_text().splitlines():
            digest, file = line.split()
            if file in ("first.swift", "trace.swift"):
                self.assertIn(digest, host)

    def test_alternating(self):
        rows = records("launch.jsonl")
        for new, old in PAIRS:
            signs = []
            for _, order in blocks(range(len(rows) // len(ARMS))):
                signs.append(order.index(new) < order.index(old))
            self.assertEqual(signs, [False, True] * (len(signs) // 2))

    def test_pid_and_peak(self):
        rows = records("launch.jsonl")
        n = len(rows) // len(ARMS)
        validate(rows, blocks(range(n)))
        rows[0]["exit"][2] = 1
        with self.assertRaisesRegex(ValueError, "RSS"):
            validate(rows, blocks(range(n)))

    def test_archive(self):
        before = sys.path.copy()
        report = runpy.run_path(str(HERE / "report.py"))
        with (HERE / "summary.csv").open() as file:
            self.assertEqual(list(csv.reader(file))[1:],
                             [list(map(str, row)) for row in report["campaign"]()])
        self.assertEqual(sys.path, before)


if __name__ == "__main__":
    unittest.main()
