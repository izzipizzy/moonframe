"""Replay recorded guest windows, then check rejection of corrupted evidence."""
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


class AsyncWindow(unittest.TestCase):
    def setUp(self):
        (base, candidate, *_) = report["records"](report["RAW"] / "main.jsonl")
        self.row = dict(candidate, condition="candidate-short")
        self.base = dict(base, condition="base-short")

    def test_replay_published_csv(self):
        self.assertEqual(report["csv_text"]().encode(), (HERE / "trials.csv").read_bytes())

    def test_measured_order_and_negative_cases(self):
        rows = report["trials"]()
        early = [r for r in rows if r["early"]]
        self.assertEqual([r["block"] for r in early], list(range(5)))
        for row in early:
            self.assertEqual(row["condition"], "candidate-short")
            self.assertEqual((row["decision"], row["admit"]), (10, 1))
            self.assertLess(row["up_publish_us"], row["up_admit_us"])
            self.assertLess(row["up_commit_us"], row["up_tick_us"])
            self.assertEqual(row["pending_commits"], 0)
        self.assertTrue(all(r["pending_commits"] for r in rows if not r["early"]))
        missed = next(r for r in rows if r["condition"] == "candidate-short" and not r["early"])
        self.assertEqual((missed["block"], missed["decision"], missed["down_commit"]), (5, 11, 0))
        self.assertFalse(any(r["wait"] for r in rows if r["condition"].endswith("-long")))

    def test_wakes_between_publication_and_admission(self):
        delays = []
        for row in report["records"](report["RAW"] / "main.jsonl"):
            if row["arm"] != "rune-candidate-parallel" or row["dwell"] != 12000:
                continue
            data = report["analyze"](dict(row, condition="candidate-short"))
            published = row["worker"][1]["published"]
            admitted = row["receipts"][1][8] + data["up_admit_us"]
            wakes = sorted((t - published, main) for kind, t, _, main in row["route"]
                           if kind == "wake" and published <= t < admitted)
            if not data["early"]:
                self.assertFalse(wakes)
                continue
            self.assertEqual([main for _, main in wakes], [0, 1])
            delays.append(wakes[0][0])
        self.assertEqual((min(delays), max(delays)), (43, 64))

    def test_paired_results(self):
        pairs = report["pairs"]()
        self.assertEqual(pairs["short"]["all"]["up_start_us"], -23564)
        self.assertEqual(pairs["short"]["all"]["up_finish_us"], -28034)
        self.assertEqual(pairs["short"]["both_wait"]["n"], 5)
        self.assertEqual(pairs["short"]["all"]["post_start_us_lower"], 5)
        self.assertEqual(pairs["long"]["both_wait"], {"n": 0})
        self.assertEqual(pairs["long"]["all"]["up_start_us_lower"], 3)
        self.assertEqual(report["groups"]()["candidate-short"]["result_first"], 5)

    def test_duplicate_request(self):
        self.row["worker"].append(self.row["worker"][1])
        with self.assertRaisesRegex(ValueError, "one query"):
            report["analyze"](self.row)

    def test_wrong_parent(self):
        self.row["worker"] = self.base["worker"]
        with self.assertRaisesRegex(ValueError, "parent"):
            report["analyze"](self.row)

    def test_wrong_origin(self):
        self.row["worker"][1]["request"]["from"] = "other"
        with self.assertRaisesRegex(ValueError, "origin"):
            report["analyze"](self.row)

    def test_stale_ticket(self):
        self.row["worker"][1]["request"] = self.base["worker"][1]["request"]
        with self.assertRaisesRegex(ValueError, "ticket"):
            report["analyze"](self.row)

    def test_incorrect_ranking(self):
        self.row["worker"][1]["result"]["ids"].reverse()
        with self.assertRaisesRegex(ValueError, "ranking"):
            report["analyze"](self.row)

    def test_late_finish(self):
        job = self.row["worker"][1]
        job["published"] = job["finish"] = self.row["receipts"][1][8] + 15000
        with self.assertRaisesRegex(ValueError, "work after result"):
            report["analyze"](self.row)

    def test_invalid_clock(self):
        self.row["worker"][0]["anchor"][1] += 10000
        with self.assertRaisesRegex(ValueError, "clock"):
            report["analyze"](self.row)

    def test_unlinked_pixel(self):
        first = next(i for i, f in enumerate(self.row["frames"]) if i and f[7])
        self.row["tags"][first] = self.row["tags"][first - 1]
        with self.assertRaisesRegex(ValueError, "first change tag"):
            report["analyze"](self.row)


if __name__ == "__main__":
    unittest.main()
