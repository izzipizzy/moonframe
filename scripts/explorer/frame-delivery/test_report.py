"""Replay the measured timings, stream metadata and guest-stage generation."""
import csv
import hashlib
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

from stage import prepare
from report import CELLS, FILES, HERE, groups, linked, load_window, order, records, verify


class Frames(unittest.TestCase):
    def test_generated_probes(self):
        hashes = verify()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "guest"
            prepare(root)
            subprocess.run([sys.executable, "-B", "frames.py", "stage"], cwd=root, check=True)
            for name in ("observe.swift", "stamps.swift", "trial.py"):
                self.assertEqual(hashlib.sha256((root / name).read_bytes()).hexdigest(), hashes[name])

    def test_pair_order(self):
        blocks = [order(i) for i in range(6)]
        for block in blocks:
            self.assertCountEqual(block, blocks[0])
        for a in blocks[0]:
            for b in blocks[0]:
                if a != b:
                    self.assertEqual(sum(row.index(a) < row.index(b) for row in blocks) * 2, len(blocks))

    def test_metadata_integrity(self):
        row = records(FILES[0])[0]
        for index, message in ((1, "display metadata"), (4, "PTS mismatch"), (7, "callback order")):
            with self.subTest(index=index):
                altered = [m.copy() for m in row["samples"]]
                altered[1][index] += 1000000
                with self.assertRaisesRegex(ValueError, message):
                    linked(dict(row, samples=altered))
        with self.assertRaisesRegex(ValueError, "unpaired"):
            linked(dict(row, samples=row["samples"][1:]))
        with self.assertRaisesRegex(ValueError, "identity"):
            linked(dict(row, samples=[row["samples"][0], *row["samples"][:-1]]))

    def test_phase_accounting(self):
        data = dict(groups())
        for name in CELLS:
            for result in data[name].values():
                self.assertEqual(result["first"] + result["display_to_callback"], result["first_callback"])
                self.assertEqual(result["dispatch"] + result["dispatch_to_callback"], result["first_callback"])
                self.assertEqual(result["callback_to_lock"] + result["lock_to_sample"], result["callback_to_sample"])
                self.assertEqual(result["first_callback"] + result["callback_to_sample"], result["post_to_sample"])
                self.assertEqual("post_to_down" in result, name.endswith("-now"))

    def test_host_counters(self):
        samples = records("quiet-load.jsonl")
        result = load_window(samples)
        self.assertTrue(0 < result["busy_percent"] <= result["max_busy_percent"] <= 100)
        with self.assertRaisesRegex(ValueError, "host order"):
            load_window(samples[::-1])

    def test_archive(self):
        before = sys.path.copy()
        api = runpy.run_path(str(HERE / "report.py"))
        for file, rows in (("summary.csv", api["campaign"]()), ("buffers.csv", api["buffers"]())):
            with (HERE / file).open() as stream:
                recorded = list(csv.reader(stream))
            if file == "summary.csv":
                recorded = recorded[1:]
            self.assertEqual(recorded, [["" if v is None else str(v) for v in row] for row in rows])
        self.assertEqual(sys.path, before)


if __name__ == "__main__":
    unittest.main()
