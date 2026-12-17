"""Replay real captures, including checks for swapped timing labels and wrong binaries."""
from collections import Counter
import csv
from itertools import permutations
import runpy
import sys
import unittest

from report import (
    FILES, HERE, driver, groups, intervals, order, records, sensitivity, trials, validate, verify,
)


class Dispatch(unittest.TestCase):
    def test_balanced_positions_and_predecessors(self):
        cells = driver["CELLS"]
        square = [order(i) for i in range(len(cells))]
        for entries in square + list(zip(*square)):
            self.assertCountEqual(entries, cells)
        neighbours = Counter(pair for row in square for pair in zip(row, row[1:]))
        self.assertEqual(neighbours, Counter(permutations(cells, 2)))

    def test_wrong_build_or_delay(self):
        hashes = verify()
        rows = records(FILES[0])
        validate(rows, [-1], hashes)
        immediate, later = rows
        with self.assertRaisesRegex(ValueError, "executable"):
            validate([dict(immediate, sha256=hashes["rune"]), later], [-1], hashes)
        with self.assertRaisesRegex(ValueError, "order"):
            validate([later, immediate], [-1], hashes)
        with self.assertRaisesRegex(ValueError, "missed delay"):
            intervals(dict(immediate, delay_ms=1000))

    def test_paired_intervals(self):
        samples = dict(groups())
        name = "parallel-minus-defer"
        for block, row in samples[name + "-delay-effect"].items():
            self.assertEqual(row["first"], row["dispatch"] + row["dispatch_to_first"])
            for metric, value in row.items():
                self.assertEqual(value, samples[name + "-later"][block][metric]
                                 - samples[name + "-now"][block][metric])

    def test_window_membership(self):
        data = dict(groups())
        for host, key, count, _, negative, indices in sensitivity():
            self.assertLessEqual(negative, count)
            self.assertEqual(count, len(indices.split()))
            for i, record in data[host + "-now"].items():
                now = record["marker_to_post"] // 1000000
                later = data[host + "-later"][i]["marker_to_post"] // 1000000
                self.assertEqual(str(i) in indices.split(), (now, later) == (0, 1), key)

    def test_previous_partition(self):
        table = trials()
        columns = next(table)
        for entry in table:
            row = dict(zip(columns, entry))
            self.assertEqual(row["first"], row["dispatch"] + row["dispatch_to_first"])
            if row["arm"].startswith("gpui"):
                self.assertIsNone(row["post_to_ready"])
            else:
                self.assertEqual(row["post_to_ready"] + row["ready_to_dispatch"], row["dispatch"])

    def test_archive(self):
        before = sys.path.copy()
        replay = runpy.run_path(str(HERE / "report.py"))
        with (HERE / "summary.csv").open() as stream:
            self.assertEqual(list(csv.reader(stream))[1:],
                             [list(map(str, row)) for row in replay["campaign"]()])
        self.assertEqual(sys.path, before)


if __name__ == "__main__":
    unittest.main()
