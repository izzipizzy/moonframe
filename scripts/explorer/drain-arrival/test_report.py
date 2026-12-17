"""Replay real windows and prove the joins fail on altered source records."""
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


class Arrival(unittest.TestCase):
    def setUp(self):
        rows = report["records"](report["RAW"] / "first.jsonl")
        self.row = next(r for r in rows if "candidate" in r["arm"] and r["service_ms"] == 65)

    def test_tables(self):
        for name, rows in zip(("trials", "events", "bursts"), (*report["replay"](), report["bursts"]())):
            with self.subTest(table=name):
                csv = report["csv_text"](rows)
                self.assertEqual(csv.encode(), (HERE / (name+".csv")).read_bytes())

    def test_deadlines_and_delivery(self):
        trials, events = report["replay"]()
        self.assertEqual(sum(r["posts"] for r in trials), len(events))
        for r in trials:
            self.assertEqual((r["missed"], r["duplicates"], r["ordered"]), (0, 0, 1))
            self.assertGreaterEqual(r["idle_us"], 1000000)
        for e in events:
            self.assertEqual(e["seq"], e["expected_seq"])
            self.assertEqual(e["post_drift_us"] + e["post_publish_us"], e["intended_publish_us"])
            self.assertEqual(e["service_ms"]*1000 + e["overshoot_us"], e["service_us"])
            self.assertEqual(e["post_finish_us"], e["post_send_us"]+e["queue_us"]+e["handoff_us"]+e["service_us"])
            self.assertLessEqual(e["post_finish_us"], e["post_publish_us"])
            if e["early"]:
                self.assertEqual(e["decision"], None if e["gap"] == "pace" else 10)
                self.assertEqual((e["guard_size"], e["flags"]),
                                 (None, None) if e["gap"] == "guard" else (1, 0))
                self.assertEqual(e["up_press_us"] is None, e["gap"] == "press")
        self.assertEqual({(e["block"],e["service_ms"],e["seq"]):e["gap"] for e in events if e["gap"]},
                         {k:v for k,v in report["GAPS"].items() if k[0] != -1})

    def test_unexpected_missing_press(self):
        self.row["drain"].remove(next(g for g in self.row["drain"] if g[1] == "press"))
        self.reject("press coverage")

    def test_missing_send(self):
        self.row["marks"].remove(next(g for g in self.row["marks"] if g[1:] == ["send","shell"]))
        self.reject("dispatch count")

    def test_burst_accounting(self):
        for b in report["bursts"]():
            self.assertEqual(b["last_intended_publish_us"] + 7*45000, b["elapsed_us"])
            if b["service_ms"] == 65:
                self.assertEqual((b["queued"], b["wait_for_send_us"]), (7, 0))
            else:
                self.assertEqual(b["queued"], 0)

    def test_paired_deltas(self):
        for ms, groups in report["burst_pairs"]().items():
            with self.subTest(service=ms):
                combined = groups["all"]
                self.assertEqual(combined["n"], groups["1"]["n"] + groups["2"]["n"])
                self.assertAlmostEqual(combined["elapsed_us"], sum(combined[key] for key in
                    ("first_send_us", "wait_for_send_us", "handoff_us", "target_us", "overshoot_us", "flush_us")))

    def test_balance(self):
        data = report["trials"]()
        for ms in (8, 65):
            order = [r["arm"] for r in data if r["service_ms"] == ms]
            self.assertEqual(order[::2].count("base"), order[::2].count("candidate"))
            self.assertTrue(all(a != b for a,b in zip(order[::2],order[1::2])))

    def reject(self, reason):
        with self.assertRaisesRegex(ValueError, reason):
            report["analyze"](self.row)

    def test_feedback_in_schedule(self):
        self.row["due"][2] = self.row["worker"][2]["finish"]
        self.reject("absolute deadlines")

    def test_changed_service_target(self):
        self.row["worker"][4]["deadline"] -= 1
        self.reject("service deadline")

    def test_reordered_response(self):
        self.row["worker"][2]["result"]["ids"].reverse()
        self.reject("worker result")

    def test_receipt_identity(self):
        self.row["receipts"][1][-1] = -1
        self.reject("native event identity")

    def test_guard_bypass(self):
        guard = next(g for g in self.row["drain"] if g[1:] == ["guard", 65536])
        guard[2] *= 2
        self.reject("invalid early action")


if __name__ == "__main__":
    unittest.main()
