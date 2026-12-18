"""Reproduce generated probe inputs and check the original, unmodified guest records."""
import csv
import hashlib
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

from report import (
    CELLS, HERE, coverage, decode, drawables, groups, match, measured_digest, order, records, validate, verify,
)


class Submit(unittest.TestCase):
    def test_staged_sources(self):
        expected = verify()
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp) / "probe"
            subprocess.run([sys.executable, "-B", HERE.parent / "frame-delivery/stage.py", stage],
                           check=True)
            for name in ("submit.py", "linger.py"):
                shutil.copyfile(HERE / name, stage / name)
            for script in ("frames.py", "submit.py"):
                subprocess.run([sys.executable, "-B", script, "stage"], cwd=stage, check=True)
            observer = (stage / "strip.swift").read_text().encode()
            self.assertEqual(measured_digest(observer), expected["strip.swift"])
            self.assertLess(observer.index(b"guard x >= 0"), observer.index(b"let start = base.advanced"))
            for name in ("trial.py", "stamps.swift", "observe.swift", "capture.py"):
                digest = hashlib.sha256((stage / name).read_text().encode()).hexdigest()
                self.assertEqual(digest, expected[name])

    def test_invalid_codes_and_ambiguous_tags(self):
        row = records("pilot")[0]
        index, _, _ = match(row)
        tag = row["tags"][index].copy()
        tag[0] ^= 1
        with self.assertRaisesRegex(ValueError, "invalid code"):
            decode(tag)
        tag = row["tags"][index].copy()
        tag[1] = 1279
        with self.assertRaisesRegex(ValueError, "location"):
            decode(tag)
        row["tags"][index] = row["tags"][index - 1]
        with self.assertRaisesRegex(ValueError, "first change tag"):
            match(row)

    def test_missing_and_duplicate_commits(self):
        row = records("pilot")[0]
        _, n, _ = match(row)
        commit = next(line for line in row["metal"] if line[:2] == ["commit", n])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            drawables(dict(row, metal=row["metal"] + [commit]))
        with self.assertRaisesRegex(ValueError, "incomplete"):
            drawables(dict(row, metal=[line for line in row["metal"] if line != commit]))
        with self.assertRaisesRegex(ValueError, "control tag"):
            match(dict(row, stripe=False))

    def test_presentation_coverage(self):
        for name, stats in coverage().items():
            self.assertGreater(stats["linked_changes"], 0)
            self.assertGreater(stats["presented_handlers"], 0)
            self.assertEqual(stats["positive_presented_times"], 0)
            self.assertLessEqual(stats["seen_drawables"], stats["acquired"])
            if name == "linger":
                self.assertEqual(stats["changed_handlers"], 0)

    def test_blocks(self):
        rows = records("paired")
        orders = [order(i) for i in range(6)]
        for a in orders[0]:
            for b in orders[0]:
                if a != b:
                    self.assertEqual(sum(block.index(a) < block.index(b) for block in orders) * 2,
                                     len(orders))
        with self.assertRaisesRegex(ValueError, "binary|condition"):
            validate([rows[1], rows[0], *rows[2:]], range(6), verify())

    def test_timing_partitions(self):
        data = dict(groups())
        for name in CELLS:
            for timing in data[name].values():
                if name.endswith("control"):
                    self.assertNotIn("commit", timing)
                    continue
                self.assertEqual(timing["dispatch"] + timing["dispatch_to_commit"], timing["commit"])
                self.assertEqual(timing["commit"] + timing["commit_to_callback"], timing["first_callback"])
                self.assertEqual(timing["commit"] + timing["commit_to_display"], timing["first"])
                self.assertLessEqual(timing["request"], timing["commit"])
                self.assertLessEqual(timing["commit"], timing["present_call"])
                self.assertLessEqual(timing["present_call"], timing["first_callback"])

    def test_offline_archive(self):
        before = sys.path.copy()
        report = runpy.run_path(str(HERE / "report.py"))
        for filename, rows in (("summary.csv", report["campaign"]()), ("links.csv", report["links"]())):
            with (HERE / filename).open() as f:
                saved = list(csv.reader(f))
            if filename == "summary.csv":
                saved = saved[1:]
            self.assertEqual(saved, [["" if v is None else str(v) for v in row] for row in rows])
        self.assertEqual(sys.path, before)


if __name__ == "__main__":
    unittest.main()
