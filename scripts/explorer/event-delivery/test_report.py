"""Use the recorded guest events and first-change frames for every replay check."""
from collections import Counter
import csv
from itertools import permutations
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

from report import CELLS, FILES, HERE, groups, intervals, order, records, rejected_block, verify


class Delivery(unittest.TestCase):
    def test_staged_driver(self):
        # The guest imports its sibling helper. Stage those exact sources in isolation.
        with tempfile.TemporaryDirectory() as folder:
            for script in (HERE / "delivery.py", HERE.parent / "startup-dispatch/dispatch.py",
                           HERE.parent / "launch-memory/run.py"):
                shutil.copyfile(script, Path(folder) / script.name)
            code = """
import delivery
import hashlib
from pathlib import Path

source = delivery.staged(Path("run.py").read_text())
print(hashlib.sha256(source.encode()).hexdigest())
for block in range(-1, len(delivery.CELLS)):
    for arm, delay, hook in delivery.order(block):
        label = "control" if not hook else "later" if delay else "now"
        print(arm.split("-")[0] + "-" + label)
"""
            lines = subprocess.check_output([sys.executable, "-B", "-c", code],
                                            cwd=folder, text=True).splitlines()
            self.assertEqual(lines[0], verify()["delivery_trial.py"])
            self.assertEqual(lines[1:], [s for b in range(-1, len(CELLS)) for s in order(b)])

    def test_balanced_blocks(self):
        square = [order(i) for i in range(len(CELLS))]
        for entries in square + list(zip(*square)):
            self.assertCountEqual(entries, CELLS)
        pairs = Counter(pair for block in square for pair in zip(block, block[1:]))
        self.assertEqual(pairs, Counter(permutations(CELLS, 2)))

    def test_event_identity_and_windows(self):
        sample = records(FILES[0])[0]
        with self.assertRaisesRegex(ValueError, "control"):
            intervals(dict(sample, hook=False))
        events = sample["receipts"]
        with self.assertRaisesRegex(ValueError, "missing"):
            intervals(dict(sample, receipts=events[:-1]))
        events[2][-1] = events[0][-1] + 1
        with self.assertRaisesRegex(ValueError, "window scope"):
            intervals(sample)
        events[0][0] += 1
        with self.assertRaisesRegex(ValueError, "identity"):
            intervals(sample)

    def test_partition(self):
        data = dict(groups())
        for label in CELLS:
            for row in data[label].values():
                self.assertEqual(row["dispatch"] + row["dispatch_to_first"], row["first"])
                if label.endswith("-control"):
                    self.assertNotIn("post_to_down", row)
                    continue
                self.assertEqual(row["post_to_down"] + row["down_to_up"] + row["up_to_dispatch"],
                                 row["dispatch"])
                self.assertEqual(row["up_to_dispatch"], row["app_up"] + row["up_return_to_dispatch"])
                self.assertEqual(row["down_to_up"], row["app_down"] + row["between_events"])

    def test_clock_alignment(self):
        # Check the observed dispatch ordering independently with each PID's own wall read.
        data = dict(groups())
        rows = records(FILES[1]) + records(FILES[2])
        selected = [r for r in rows if r["block"] != 1] + records(FILES[3])
        for row in selected:
            if not row["hook"]:
                continue
            host = row["arm"].split("-")[0]
            label = host + ("-later" if row["delay_ms"] else "-now")
            timing = data[label][row["block"]]
            up = row["receipts"][1]
            send = next(t for t, stage, owner in row["marks"]
                        if (stage, owner) == ("send", "shell"))
            delta = send - up[6] + (up[5] + up[7]) / 2 - up[8]
            self.assertLessEqual(abs(delta - timing["up_return_to_dispatch"]), timing["offset_error"])
            self.assertGreater(timing["up_to_dispatch"], timing["offset_error"])
            self.assertGreater(abs(delta), timing["offset_error"])
            self.assertEqual(delta < 0, host == "gpui")

    def test_invalid_display(self):
        original, gap = rejected_block(verify())
        self.assertLess(gap, 0)
        self.assertEqual(len(original), len(CELLS))

    def test_archive(self):
        before = sys.path.copy()
        replay = runpy.run_path(str(HERE / "report.py"))
        with (HERE / "summary.csv").open() as file:
            self.assertEqual(list(csv.reader(file))[1:],
                             [list(map(str, row)) for row in replay["campaign"]()])
        self.assertEqual(before, sys.path)


if __name__ == "__main__":
    unittest.main()
