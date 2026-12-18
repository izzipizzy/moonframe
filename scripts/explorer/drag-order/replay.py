"""Verify ordering and wake consumption from real Rune libtest output."""
import csv
import gzip
import io
from itertools import product
from pathlib import Path
import sys
import unittest

RAW = Path(__file__).resolve().parents[1] / "raw/drag-order"


def records(log, candidate):
    if "test result: ok. 1 passed; 0 failed" not in log:
        raise ValueError("incomplete test")
    rows = [line.split("ORDER ", 1)[1] for line in log.splitlines() if "ORDER " in line]
    cases = product((1, 6, 64), ("inside", "outside", "cancel"), (0, 1))
    for row, (interval, ending, armed) in zip(rows, cases, strict=True):
        every, case, wake, early, commits, polls, actions = row.split()
        if (int(every), case, int(wake)) != (interval, ending, armed):
            raise ValueError("different scenario")
        if (int(early), int(commits), int(polls)) != (int(candidate and not armed), 48//interval+1, 1+armed):
            raise ValueError("unexpected press, commit or timer count")
        expected = ["open", "Down0", *(f"Move{i}" for i in range(1, 49))]
        expected.extend({"inside": ["Up48", "click"], "outside": ["Move100", "Up100"],
                         "cancel": ["Cancel48"]}[ending])
        if actions.split(",") != expected:
            raise ValueError("changed drag sequence")
        yield interval, ending, armed, early, commits, polls, actions


def read(arm):
    return gzip.decompress((RAW / (arm + ".log.gz")).read_bytes()).decode()


def summary():
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow("arm interval ending timer_pending early commits timer_polls events".split())
    for arm in ("base", "candidate"):
        for row in records(read(arm), arm == "candidate"):
            writer.writerow((arm, *row))
    return out.getvalue()


class DragOrder(unittest.TestCase):
    def test_trace(self):
        self.assertEqual((RAW / "samples.csv").read_text(), summary())

    def test_rejected_traces(self):
        log = read("candidate")
        for before, after in (("Move35", "Move34"), ("Cancel48", "Up48"), ("Up48,click", "Up48"),
                              ("inside 1 0", "inside 1 1"), ("1 49 1 open", "1 49 2 open"),
                              ("test result: ok", "test result: FAILED")):
            with self.subTest(before=before), self.assertRaises(ValueError):
                list(records(log.replace(before, after, 1), True))


if __name__ == "__main__":
    if sys.argv[1:] == ["--csv"]:
        sys.stdout.write(summary())
    else:
        unittest.main()
