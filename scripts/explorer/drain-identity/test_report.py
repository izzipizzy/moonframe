"""Check the recorded four-cell experiment and reject damaged guard joins."""
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


class QueueIdentity(unittest.TestCase):
    def setUp(self):
        data = report["records"](report["RAW"] / "first.jsonl")
        self.row = next(r for r in data if any(len(names) == 2 for t,v,names in r["guards"]))
        self.guard = next(g for g in self.row["guards"] if len(g[2]) == 2)

    def test_published_csv(self):
        for name, data in zip(("trials", "events", "guards"), report["replay"]()):
            with self.subTest(table=name):
                self.assertEqual(report["csv_text"](data).encode(), (HERE / (name+".csv")).read_bytes())

    def test_action_sequence(self):
        trials, events, _ = report["replay"]()
        self.assertEqual(sum(r["posts"] for r in trials), len(events))
        for trial in trials:
            self.assertEqual((trial["missed"],trial["duplicates"],trial["ordered"]), (0,0,1))
            self.assertGreaterEqual(trial["idle_us"], 1000000)
        for event in events:
            self.assertEqual(event["seq"], event["expected_seq"])
            self.assertLessEqual(event["up_send_us"], event["up_read_us"])
            self.assertLessEqual(event["up_finish_us"], event["up_publish_us"])

    def test_two_entries(self):
        pairs = [e for e in report["events"]() if e["size"] == 2]
        self.assertEqual({e["flags"] for e in pairs}, {0, 512})
        for e in pairs:
            self.assertEqual((e["motion"], e["early"], e["order_match"]), (1, 0, 1))
            self.assertEqual(e["stamps"], "SD")
            if e["flags"]:
                self.assertEqual(e["ran"], "Physical,PressPrimary")
                self.assertEqual(e["move_before_guard"], 0)
                self.assertLessEqual(e["second_run_us"], e["up_send_us"])
            else:
                self.assertEqual(e["ran"], "PressPrimary,Hover")
                self.assertEqual(e["move_before_guard"], 1)
                self.assertEqual(e["move_tag"], 101 + (e["seq"] - 1) * 4)
                self.assertLessEqual(e["move_return_us"], e["guard_us"])
                self.assertLessEqual(e["guard_us"], e["first_run_us"])
                self.assertLessEqual(e["first_run_us"], e["up_send_us"])
                self.assertLessEqual(e["up_send_us"], e["second_run_us"])

    def test_unpaired_nonpress(self):
        guards = [g for g in report["guards"]() if g["unpaired"]]
        self.assertEqual([g["order"] for g in guards], ["Hover:S"])

    def test_no_move_control(self):
        for key, group in report["groups"]().items():
            if key.startswith("control"):
                self.assertEqual((group["moves"],group["app_moves"]), (0,0))
            else:
                self.assertEqual(group["moves"], group["n"] * 60)
                self.assertGreater(group["app_moves"], 0)

    def reject(self, message):
        with self.assertRaisesRegex(ValueError, message):
            report["analyze"](self.row)

    def test_reversed_queue(self):
        self.guard[2].reverse()
        self.reject("first stamp|primary guard")

    def test_lost_action(self):
        self.guard[2].pop()
        self.reject("queue length")

    def test_lost_snapshot(self):
        self.row["guards"].remove(self.guard)
        self.reject("missing queue")

    def test_lost_primary_invocation(self):
        self.row["ran"].remove(next(r for r in self.row["ran"] if r[1] == "PressPrimary"))
        self.reject("primary action count")

    def test_unrelated_receipt(self):
        self.row["receipts"][1][-1] = -1
        self.reject("native event identity")

    def test_wrong_provider_result(self):
        self.row["worker"][1]["result"]["ids"].reverse()
        self.reject("worker result")


if __name__ == "__main__":
    unittest.main()

