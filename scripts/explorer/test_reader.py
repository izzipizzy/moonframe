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


class Checked(TestCase):
    def test_reproduce_checked_rows(self):
        import checked
        stream = StringIO()
        with redirect_stdout(stream):
            checked.report()
        journal = checked.RAW.parents[3] / "plans" / "checked-measurements.md"
        self.assertEqual(stream.getvalue(), journal.read_text())

    def test_reject_changed_windows_and_outputs(self):
        import checked
        records = checked.rows("churn")
        for key in ("rows", "ns", "left_reads", "right_reads", "fingerprint", "scenario", "sample"):
            bad = [*records[:-1], {**records[-1], key: "0"}]
            with self.subTest(key=key), self.assertRaises(ValueError):
                checked.churn(bad)
        with self.assertRaises(ValueError):
            checked.memory(checked.rows("after-memory")[:-1])


class Transfer(TestCase):
    def test_reproduce_transfer_tables(self):
        import transfer
        stream = StringIO()
        with redirect_stdout(stream):
            transfer.report()
        journal = transfer.RAW.parents[3] / "plans" / "transfer-measurements.md"
        self.assertEqual(stream.getvalue(), journal.read_text())

    def test_reject_changed_notes_or_missing_work(self):
        import transfer
        records = transfer.rows("third", transfer.RAW)
        for key in ("rows", "ns", "total", "fingerprint", "build", "stage", "reuse"):
            bad = [*records[:-1], {**records[-1], key: "0"}]
            with self.subTest(key=key), self.assertRaises(ValueError):
                transfer.check_notes(bad)
        with self.assertRaises(ValueError):
            transfer.check_notes(records[:-1])
