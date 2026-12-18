"""Replay the complete study and reject corrupted real records."""
import csv
import io
from pathlib import Path
import runpy
import unittest

report = runpy.run_path(str(Path(__file__).with_name("report.py")))


class Evidence(unittest.TestCase):
    def setUp(self):
        self.rows = report["records"](report["RAW"] / "main.jsonl")

    def test_schedule_and_trace(self):
        data = report["trials"]()
        self.assertEqual(len(data), len(self.rows))
        self.assertEqual(set(report["groups"]()), set(report["driver"]["CELLS"]))
        self.assertEqual(len(data), len({(r["block"], r["condition"]) for r in data}))

    def test_published_rows_match_verified_raw(self):
        data = report["trials"]()
        text = io.StringIO()
        writer = csv.DictWriter(text, fieldnames=list(data[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(data)
        self.assertEqual(text.getvalue().encode(), (report["HERE"] / "trials.csv").read_bytes())
        for r in data:
            self.assertEqual(r["tag"], r["prior_sample"] + 1)
            if r["early"]:
                self.assertLess(r["up_send_us"], r["up_tick_us"])

    def test_duplicate_press_is_rejected(self):
        row = self.rows[0]
        row["drain"].append(next(e for e in row["drain"] if e[1] == "press"))
        with self.assertRaisesRegex(ValueError, "press count"):
            report["analyze"](row)

    def test_intervention_is_rejected(self):
        row = self.rows[0]
        row["route"].append(["declined", 0, 0, -1])
        with self.assertRaisesRegex(ValueError, "intervention"):
            report["analyze"](row)

    def test_lost_drawable_link_is_rejected(self):
        row = self.rows[0]
        del row["tags"][-1]
        with self.assertRaisesRegex(ValueError, "unpaired tags"):
            report["analyze"](row)


if __name__ == "__main__":
    unittest.main()
