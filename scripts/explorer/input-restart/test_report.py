"""Regression checks on the complete recordings and deliberate corruption of copies."""
from collections import Counter
import hashlib
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


def gated():
    return next(row for name in ("blocks-a", "blocks-b") for row in report["read"](name)
                if any(k == "declined" for k, *_ in row["route"]))


class Restart(unittest.TestCase):
    def test_schedule(self):
        cells = report["driver"]["CELLS"]
        orders = [report["driver"]["order"](i) for i in range(len(cells))]
        for row in orders + list(zip(*orders)):
            self.assertCountEqual(row, cells)
        neighbors = Counter((a, b) for row in orders for a, b in zip(row, row[1:]))
        self.assertEqual(neighbors, Counter((a, b) for a in cells for b in cells if a != b))

    def test_reconstruct(self):
        hashes = report["verify"]()
        with tempfile.TemporaryDirectory() as folder:
            stage = Path(folder) / "stage"
            subprocess.run([sys.executable, "-B", str(HERE.parent / "frame-delivery/stage.py"),
                            str(stage)], check=True)
            for file in ("input-route/Match.m", "input-pacing/pacing.py", "frame-submit/Submit.m",
                         "frame-submit/submit.py", "input-restart/restart.py"):
                shutil.copy(HERE.parent / file, stage)
            for script in ("frames.py", "submit.py", "pacing.py", "restart.py"):
                subprocess.run([sys.executable, "-B", script, "stage"], cwd=stage, check=True)
            for path in stage.rglob("*"):
                if path.is_file():
                    name = path.relative_to(stage).as_posix()
                    self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), hashes[name], name)

    def test_csv(self):
        for name, args in (("routes", ["--routes"]), ("summary", []), ("matched", ["--matched"])):
            data = subprocess.check_output([sys.executable, "-IB", str(HERE / "report.py"), *args],
                                           cwd=HERE.parent)
            self.assertEqual(data, (HERE / (name + ".csv")).read_bytes())

    def test_commit_history(self):
        for column, expected in ((2, "last Metal commit"), (3, "link state")):
            row = gated()
            decline = next(t for k, t, *_ in row["route"] if k == "declined")
            event = next(e for e in row["route"] if e[:2] == ["attempt", decline])
            event[column] ^= 1
            with self.subTest(field=expected), self.assertRaisesRegex(ValueError, expected):
                report["restart"](row)

    def test_reject_missing_decline(self):
        row = gated()
        row["route"] = [e for e in row["route"] if e[0] != "declined"]
        with self.assertRaises(ValueError):
            report["restart"](row)

    def test_restart_spacing(self):
        # Regression checks on these recordings after collection, not filters.
        declined = []
        eligible = Counter()
        for meta, m, detail in report["trials"]():
            if meta["block"] < 0 or meta["condition"].startswith("gpui"):
                continue
            self.assertIsNone(detail["presented_gap"])
            self.assertEqual(detail["under_period"], int(m["commit_gap"] < detail["period_us"]))
            if detail["eligible"]:
                eligible[meta["condition"]] += 1
                self.assertEqual(detail["down_commit"], 1)
                self.assertEqual(detail["attempt_tag"], detail["prior_sample_tag"])
                self.assertEqual(detail["tick_before_send"], int("declined" not in detail))
            if "declined" in detail:
                declined.append(meta["block"])
                self.assertEqual(detail["decline_undercut"], 1)
            else:
                self.assertEqual(detail["under_period"], 0)
        self.assertEqual(declined, list(range(5)))
        self.assertEqual(eligible, {"rune-trace-short": 6, "rune-gate-short": 5, "rune-skip-short": 4})

    def test_wrong_drawable(self):
        row = gated()
        index = next(i for i, f in enumerate(row["frames"]) if i and f[7])
        row["tags"][index] = row["tags"][index - 1]
        with self.assertRaises(ValueError):
            report["restart"](row)

    def test_timing_partitions(self):
        for meta, m, detail in report["trials"]():
            self.assertEqual(m["dispatch"] + m["dispatch_to_commit"], m["commit"])
            self.assertEqual(m["commit"] + m["commit_to_callback"], m["first_callback"])
            self.assertEqual(m["up_return_to_commit"] + m["commit_to_callback"],
                             m["up_return_to_callback"])
            self.assertLess(detail["prior_sample_tag"], detail["tag"])
            if "declined" in detail:
                self.assertEqual(meta["condition"], "rune-gate-short")
                self.assertLess(detail["attempt_age"], 25000)
                self.assertLess(detail["declined"], m["dispatch"])
                self.assertLess(detail["declined"], detail["resumed"])
        groups = dict(report["groups"]())
        for left, right in report["PAIRS"]:
            delta = groups[left + "-minus-" + right]
            self.assertEqual(list(delta), list(range(6)))
            for b, metrics in delta.items():
                for key, value in metrics.items():
                    self.assertEqual(value, groups[left][b][key] - groups[right][b][key])


if __name__ == "__main__":
    unittest.main()
