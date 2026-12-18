"""Real recording checks plus rejection of evidence corruption."""
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


class ServiceControl(unittest.TestCase):
    def setUp(self):
        self.row = report["records"](report["RAW"] / "main.jsonl")[0]

    def test_published_csvs(self):
        for name, rows in zip(("trials", "events", "gestures"), report["replay"]()):
            with self.subTest(table=name):
                self.assertEqual((HERE / (name+".csv")).read_bytes(), report["csv_text"](rows).encode())

    def test_accounting(self):
        trials, events, moves = report["replay"]()
        self.assertEqual(len(events), sum(t["posts"] for t in trials))
        self.assertEqual(len(moves), 60*len(trials))
        for event in events:
            self.assertEqual(event["seq"], event["expected_seq"])
            self.assertEqual(event["up_send_us"] + event["queue_us"] + event["handoff_us"],
                             event["up_start_us"])
            self.assertEqual(event["up_start_us"] + event["service_us"], event["up_finish_us"])
            self.assertEqual(event["overshoot_us"], event["service_us"] - 1000 * event["service_ms"])
            self.assertGreaterEqual(event["overshoot_us"], 0)

    def test_real_under_and_over_load(self):
        groups = report["groups"]()
        for arm in ("base", "candidate"):
            fast, slow = (groups[f"{arm}-{s}"] for s in (8, 65))
            self.assertLess(fast["service_us"], fast["interval_us"])
            self.assertGreater(slow["service_us"], slow["interval_us"])
            self.assertLess(fast["queued"], slow["queued"])
            for trial in (fast, slow):
                self.assertEqual(trial["posts"], trial["actions"])
                self.assertEqual(trial["ordered"], trial["n"])
                self.assertGreaterEqual(trial["idle_us"], 1000000*trial["n"])
                self.assertGreater(trial["app_moves"], 0)
                self.assertGreater(trial["missing_moves"], 0)

    def reject(self, message):
        with self.assertRaisesRegex(ValueError, message):
            report["analyze"](self.row)

    def test_wrong_duration(self):
        self.row["service_ms"] = 65
        self.reject("service deadline")

    def test_bad_sequence(self):
        self.row["worker"][3]["request"]["message"]["seq"] = 1
        self.reject("action sequence")

    def test_wrong_move_target(self):
        self.row["moves"][1][1] += 1
        self.reject("move path")

    def test_noncausal_move(self):
        self.row["motion"][0][2] = self.row["post"] - 1
        self.reject("move before post")

    def test_wrong_click_source(self):
        self.row["receipts"][4][-1] = 1
        self.reject("native event identity")

    def test_invalid_result(self):
        self.row["worker"][1]["result"]["ids"].reverse()
        self.reject("worker result")

    def test_short_idle(self):
        self.row["end"][0] = self.row["idle"][2]+999999
        self.reject("idle coverage")


if __name__ == "__main__":
    unittest.main()
