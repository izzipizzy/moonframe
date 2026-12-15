"""Keep the allocation experiment comparable to its uninstrumented control."""
import csv
from contextlib import redirect_stdout
from io import StringIO
from unittest import TestCase

from reader import RAW, report, validate


class Reader(TestCase):
    def test_reproduce_tables(self):
        stream = StringIO()
        with redirect_stdout(stream):
            report()
        journal = RAW.parents[3] / "plans" / "reader-measurements.md"
        self.assertEqual(stream.getvalue(), journal.read_text())

    def test_reject_missing_instrumentation_and_impossible_counts(self):
        with (RAW / "count.csv").open(newline="") as stream:
            row = next(csv.DictReader(stream))
        for side in ("left", "right"):
            for key in ("alloc", "realloc", "bytes"):
                for count in (0, -1, int(row[f"{side}_{key}"]) + 1):
                    with self.subTest(side=side, key=key, count=count), self.assertRaises(ValueError):
                        validate({**row, f"{side}_child_{key}": str(count)}, True)
