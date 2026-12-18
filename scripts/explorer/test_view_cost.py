"""Check the recorded comparisons, including the discarded first samples."""
import csv
from unittest import TestCase

from report import RAW, check_view
from view_cost import CONTROLS, PROBES, schedule

FOLDER = RAW / "view-cost"


class ViewCost(TestCase):
    def test_one_checked_replay_per_build_in_order(self):
        for name, builds in (("inbox", CONTROLS), ("probe", PROBES)):
            with (FOLDER / f"{name}.csv").open(newline="") as stream:
                for row, expected in zip(csv.DictReader(stream), schedule(builds), strict=True):
                    self.assertEqual(tuple(row[k] for k in ("build", "batch", "mode", "sample")),
                                     expected)
                    check_view(row, name == "probe")

    def test_reject_mismatched_work_or_overlapping_times(self):
        with (FOLDER / "probe.csv").open(newline="") as stream:
            row = next(csv.DictReader(stream))
        for key in ("left_nodes", "right_count", "left_reads", "right_draws", "left_request",
                    "left_install_ns", "right_view_ns", "left_read_ns", "apply_pair_ns"):
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_view({**row, key: "0"}, True)

    def test_early_probes_still_did_the_same_work(self):
        for path in (FOLDER / "early").glob("*.csv"):
            with path.open(newline="") as stream:
                for row, (_, batch, mode, sample) in zip(csv.DictReader(stream), schedule(("only",)),
                                                         strict=True):
                    self.assertEqual((row["batch"], row["mode"], row["sample"]),
                                     (batch, mode, sample))
                    check_view(row, True)
