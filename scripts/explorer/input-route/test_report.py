"""Replay real rows and reject corrupt evidence."""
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
    return next(r for r in report["read"]("paired")
                if r["arm"] == "rune-parallel" and r["mode"] == mode)


class Route(unittest.TestCase):
    def test_replay(self):
        for file, args in (("routes", ["--routes"]), ("summary", []), ("prior", ["--prior"])):
            output = subprocess.check_output([sys.executable, "-IB", str(HERE / "report.py"), *args],
                                             cwd=HERE.parent)
            self.assertEqual(output, (HERE / (file + ".csv")).read_bytes())
            if file == "routes":
                rows = list(csv.DictReader(io.StringIO(output.decode())))
                self.assertEqual(len(rows), 60)
                self.assertEqual(sum(r["batch"] == "paired" for r in rows), 36)

    def test_driver_matches_guest(self):
        hashes = report["verify"]()
        with tempfile.TemporaryDirectory() as folder:
            stage = Path(folder) / "stage"
            subprocess.run([sys.executable, "-B", str(HERE.parent / "frame-delivery/stage.py"),
                            str(stage)], check=True)
            for name in ("match.py", "Match.m", "Route.m", "variants.py"):
                shutil.copy(HERE / name, stage)
            for script in ("frames.py", "match.py", "variants.py"):
                args = [] if script == "variants.py" else ["stage"]
                subprocess.run([sys.executable, "-B", script, *args], cwd=stage, check=True)
            for file in stage.rglob("*"):
                if file.is_file() and file.name != "variants.py":
                    name = file.relative_to(stage).as_posix()
                    self.assertEqual(hashlib.sha256(file.read_bytes()).hexdigest(), hashes[name], name)

    def test_partitions_and_conditions(self):
        groups = dict(report["groups"]())
        for condition, blocks in groups.items():
            self.assertEqual(list(blocks), list(range(6)))
            if "-minus-" in condition:
                continue
            for m in blocks.values():
                self.assertEqual(m["dispatch"], m["post_to_down"] + m["down_to_up"] +
                                 m["app_up"] + m["up_return_to_dispatch"])
                if "dequeue_up" in m:
                    self.assertEqual(m["between_events"], m["down_return_to_poll"] +
                                     m["up_poll"] + m["up_to_app"])
        self.assertEqual(sum(v["withheld_to_dispatch"] > 0 for v in groups["rune-skip"].values()), 1)
        paced = [v for mode in ("rune-trace", "rune-skip") for v in groups[mode].values()]
        self.assertEqual(sum(m["tick_to_dispatch"] > 0 for m in paced), 3)
        for m in paced:
            self.assertEqual(m["up_return_to_dispatch"], m["up_return_to_tick"] + m["tick_to_dispatch"])

    def test_missing_dequeue_or_wake(self):
        for kind in ("down", "up", "wake", "observer", "registered", "tick"):
            row = sample("trace")
            row["route"] = [e for e in row["route"] if e[0] != kind]
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                report["intervals"](row, "paired")

    def test_incorrect_event_identity(self):
        row = sample("trace")
        report["one"](row["route"], "up")[3] += 1
        with self.assertRaisesRegex(ValueError, "dequeue up"):
            report["intervals"](row, "paired")

    def test_reject_bad_intervention(self):
        row = sample("skip")
        row["route"].append(report["one"](row["route"], "withheld"))
        with self.assertRaisesRegex(ValueError, "one withheld"):
            report["intervals"](row, "paired")
        row = sample("fallback")
        row["route"].append(next(e for e in sample("trace")["route"] if e[0] == "tick"))
        with self.assertRaisesRegex(ValueError, "fallback"):
            report["intervals"](row, "paired")

    def test_unmatched_block(self):
        rows = report["read"]("paired")
        rows[0], rows[1] = rows[1], rows[0]
        with self.assertRaisesRegex(ValueError, "binary"):
            list(report["validate"](rows, "paired", report["verify"]()))


if __name__ == "__main__":
    unittest.main()
