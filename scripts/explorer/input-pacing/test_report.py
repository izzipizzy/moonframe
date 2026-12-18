"""Replay the guest log and verify the order and observable intervention."""
from collections import Counter
import csv
import hashlib
import io
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


def sample(mode):
    return next(row for row in report["read"]("paired")
                if row["mode"] == mode and row["arm"] == "rune-parallel")


class Pacing(unittest.TestCase):
    def test_schedule(self):
        cells = report["driver"]["CELLS"]
        orders = [report["order"](i) for i in range(len(cells))]
        for items in orders + list(zip(*orders)):
            self.assertCountEqual(items, cells)
        neighbors = Counter((a, b) for order in orders for a, b in zip(order, order[1:]))
        self.assertEqual(neighbors, Counter((a, b) for a in cells for b in cells if a != b))

    def test_archived_csv(self):
        for name, args in (("routes", ["--routes"]), ("summary", []),
                           ("age", ["--age"]), ("halves", ["--halves"])):
            output = subprocess.check_output([sys.executable, "-IB", str(HERE / "report.py"), *args],
                                             cwd=HERE.parent)
            self.assertEqual(output, (HERE / (name + ".csv")).read_bytes())
            if name == "routes":
                rows = list(csv.DictReader(io.StringIO(output.decode())))
                self.assertEqual(len(rows), 68)
                self.assertEqual(sum(row["block"] == "-1" for row in rows), 4)

    def test_recreate_stage(self):
        hashes = report["verify"]()
        with tempfile.TemporaryDirectory() as folder:
            stage = Path(folder) / "stage"
            subprocess.run([sys.executable, "-B", str(HERE.parent / "frame-delivery/stage.py"),
                            str(stage)], check=True)
            for file in (HERE / "pacing.py", HERE.parent / "input-route/Match.m",
                         HERE.parent / "input-route/match.py"):
                shutil.copy(file, stage)
            for script in ("frames.py", "match.py", "pacing.py"):
                subprocess.run([sys.executable, "-B", script, "stage"], cwd=stage, check=True)
            for file in stage.rglob("*"):
                if file.is_file():
                    name = file.relative_to(stage).as_posix()
                    self.assertEqual(hashlib.sha256(file.read_bytes()).hexdigest(), hashes[name], name)

    def test_partitions(self):
        groups = dict(report["groups"]())
        for key, blocks in groups.items():
            self.assertEqual(list(blocks), list(range(8)))
            if "-minus-" in key:
                continue
            for m in blocks.values():
                self.assertEqual(m["dispatch"], m["post_to_down"] + m["down_to_up"] +
                                 m["app_up"] + m["up_return_to_dispatch"])
                self.assertEqual(m["first_callback"], m["dispatch"] + m["dispatch_to_callback"])
                if key.startswith("rune"):
                    self.assertEqual(m["dispatch_to_callback"],
                                     m["dispatch_to_submit"] + m["submit_to_callback"])
                    self.assertEqual(m["up_return_to_dispatch"],
                                     m["up_return_to_tick"] + m["tick_to_dispatch"])
        for left, right in report["PAIRS"]:
            delta = groups[left + "-minus-" + right]
            for block, metrics in delta.items():
                for key, value in metrics.items():
                    self.assertEqual(value, groups[left][block][key] - groups[right][block][key])

    def test_no_imputation(self):
        missing = [(m["condition"], m["block"]) for m, metrics, _ in report["trials"]()
                   if "exact" not in metrics]
        self.assertEqual(missing, [("rune-skip-early", 7)])
        counts = {(label, k): count for label, k, count, *_ in report["campaign"]()}
        for label in ("rune-skip-early", "rune-skip-early-minus-rune-trace-early",
                      "rune-skip-early-minus-rune-skip-idle"):
            self.assertEqual(counts[label, "exact"], 7)
            self.assertEqual(counts[label, "first_callback"], 8)

    def test_tick_order(self):
        # Checks on the full saved evidence after collection, never filters.
        modes = Counter()
        for meta, metrics, detail in report["trials"]():
            if meta["block"] < 0 or "tick" not in detail:
                continue
            if "once" in meta["condition"]:
                if "declined" in detail:
                    self.assertLess(detail["declined"], detail["restarted"])
                    modes["recovered"] += 1
                continue
            band = detail["age_band"]
            self.assertEqual(detail["tick_before_dispatch"], int(band == "recent"))
            self.assertEqual(metrics["tick_to_dispatch"] > 0,
                             detail["up_anchor_tick_to_dispatch"] > 0)
            modes[band] += 1
        self.assertEqual(modes, Counter(recent=7, older=25, recovered=14))

    def test_invalid_decline(self):
        row = sample("once")
        armed = report["route"]["one"](row["route"], "armed")
        row["route"] = [e for e in row["route"] if e[0] != "declined"]
        t = armed[1] + armed[2]
        row["route"].append(["declined", t, t, -6660])
        with self.assertRaisesRegex(ValueError, "decline"):
            report["intervals"](row)
        row["route"].append(["declined", t, t, -6660])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            report["intervals"](row)

    def test_missing_tick_or_skip(self):
        for kind in ("withheld", "period"):
            row = sample("skip")
            row["route"] = [e for e in row["route"] if e[0] != kind]
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                report["intervals"](row)

    def test_wrong_delay(self):
        rows = report["read"]("paired")
        rows[0]["delay_ms"] = 250
        with self.assertRaisesRegex(ValueError, "condition"):
            list(report["validate"](rows, range(8), report["verify"]()))


if __name__ == "__main__":
    unittest.main()
