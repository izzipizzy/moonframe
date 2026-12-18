"""Replay the captured windows and reject corrupt event, timing and result records."""
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


class RepeatedClicks(unittest.TestCase):
    def setUp(self):
        self.row = report["records"](report["RAW"] / "main.jsonl")[1]

    def test_both_published_tables(self):
        trials, events = report["replay"]()
        for name, data in (("trials", trials), ("events", events)):
            with self.subTest(table=name):
                self.assertEqual((HERE / (name + ".csv")).read_bytes(), report["csv_text"](data).encode())

    def test_every_target(self):
        trials, events = report["replay"]()
        for window in trials:
            subset = [e for e in events if (e["block"], e["arm"]) == (window["block"], window["arm"])]
            self.assertEqual([e["lane"] for e in subset], report["driver"]["LANES"])
            self.assertEqual(window["actions"], window["posts"])
            self.assertEqual((window["ordered"], window["green"]), (1, 1))
            self.assertEqual((window["missed"], window["duplicates"]), (0, 0))

    def test_real_coverage_and_idle(self):
        groups = report["groups"]()
        self.assertEqual(groups["candidate"]["restart_waits"], groups["candidate"]["early"])
        self.assertEqual(groups["candidate"]["early"], 19)
        self.assertEqual(groups["base"]["early"], 0)
        for arm, summary in groups.items():
            self.assertGreater(summary["busy"], 0)
            self.assertGreater(summary["ticks"], 0)
            self.assertGreater(summary["commits"], 0)
            self.assertGreaterEqual(summary["idle_us"], summary["n"] * 1000000)
            self.assertEqual(summary["idle_ticks"] + summary["idle_commits"] + summary["idle_polls"], 0)
            self.assertEqual(report["workload"]()[arm]["idle_metal"], 0)

    def test_matched_order_and_limits(self):
        groups = report["matched"]()
        self.assertEqual(groups["both_restart_wait"]["n"], 6)
        self.assertEqual(groups["both_running_wait"]["n"], 60)
        self.assertLess(groups["openers"]["up_finish_us"], 0)
        self.assertGreater(groups["later"]["up_finish_us"], 0)
        self.assertEqual(report["pairs"]()["up_send_us"]["median"], -2591.25)

    def reject(self, message):
        with self.assertRaisesRegex(ValueError, message):
            report["analyze"](self.row)

    def test_dropped_native_event(self):
        del self.row["receipts"][1]
        self.reject("receipt count")

    def test_repeated_native_id(self):
        self.row["receipts"][4][-1] = self.row["receipts"][0][-1]
        self.reject("native event identity")

    def test_duplicate_send(self):
        self.row["marks"].append(next(r for r in self.row["marks"] if r[1] == "send"))
        self.reject("dispatch count")

    def test_out_of_order_query(self):
        jobs = self.row["worker"]
        jobs[1], jobs[2] = jobs[2], jobs[1]
        self.reject("action sequence")

    def test_wrong_lane_prefix(self):
        self.row["worker"][4]["result"]["lanes"] = self.row["worker"][3]["result"]["lanes"]
        self.reject("worker result")

    def test_incorrect_rank(self):
        self.row["worker"][3]["result"]["ids"].reverse()
        self.reject("worker result")

    def test_invalid_guard(self):
        guard = next(item for item in self.row["drain"] if item[1:] == ["guard", 65536])
        guard[2] += 1
        self.reject("invalid early action")

    def test_short_idle(self):
        self.row["end"][0] = self.row["idle"][2] + 999999
        self.reject("idle coverage")

    def test_corrupt_tag(self):
        self.row["tags"][-1][0] ^= 1
        self.reject("invalid code")


if __name__ == "__main__":
    unittest.main()
