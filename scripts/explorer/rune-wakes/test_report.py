"""Check the archived native launches and reject altered traces."""
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE/"report.py"))


class WakeTrace(unittest.TestCase):
    def setUp(self):
        self.sample = report["read"]("left")[4]

    def test_csv_reconstruction(self):
        for name, rows in zip(("trials","submissions"), report["replay"]()):
            self.assertEqual((HERE/(name+".csv")).read_bytes(), report["csv_text"](rows).encode())

    def test_last_press_and_drain(self):
        windows, rows = report["replay"]()
        for w in windows:
            self.assertEqual((w["clicks"],w["after500"]), (27,0))
            key = w["launch"], w["arm"]
            draws = [r for r in rows if (r["launch"],r["arm"]) == key]
            tail = [r for r in draws if r["tail"]]
            if w["speed"]:
                self.assertTrue(any(r["anim"] == 1 for r in tail))
                self.assertFalse(any(r["same"] for r in tail))
                continue
            self.assertEqual([r["why"] for r in tail], ["1"] if w["arm"]=="candidate" else ["1","-"])
            prior = draws[-len(tail)-1]
            self.assertEqual((prior["press"],prior["why"],prior["idle"],prior["same"]), (1,"2",1,0))
            for r in tail:
                self.assertEqual((r["trigger"],r["app_wakes"],r["app_redraws"]), ("tick",2,1))
                self.assertEqual((r["idle"],r["same"],r["stale"],r["timer"],r["anim"],r["queue"]),
                                 (1,1,0,0,0,0))

    def test_unrelated_commit(self):
        commit = next(item for item in self.sample["metal"] if item[0]=="commit")
        commit[2] = 1
        with self.assertRaisesRegex(ValueError, "outside bracket"):
            report["analyze"](self.sample)

    def test_missing_probe(self):
        self.sample["probe"].pop()
        with self.assertRaisesRegex(ValueError, "missing probe"):
            report["analyze"](self.sample)

    def test_policy_bypass(self):
        self.sample["rules"][0] = [0,1,0,1]
        with self.assertRaisesRegex(ValueError, "policy"):
            report["analyze"](self.sample)

    def test_idle_cutoff(self):
        self.sample["stop_us"] -= 1000000
        with self.assertRaisesRegex(ValueError, "quiet interval"):
            report["analyze"](self.sample)

    def test_invalid_color(self):
        self.sample["clicks"][-1][0][5] = 0
        with self.assertRaises(AssertionError):
            report["analyze"](self.sample)


if __name__ == "__main__":
    unittest.main()
