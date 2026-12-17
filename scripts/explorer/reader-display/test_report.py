"""Offline checks over measured receipts, including extraction without any checkout."""
import copy
import csv
import io
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, records, regenerate, matched, timeline


class Display(unittest.TestCase):
    def test_tables_and_signed_durations(self):
        tables = regenerate(RAW)
        for filename, text in tables.items():
            self.assertEqual((RAW/filename).read_text(), text)
        rows = list(csv.DictReader(io.StringIO(tables["samples.csv"])))
        self.assertEqual(len(rows), 16*28)
        for row in rows:
            num = lambda key: float(row[key+"_us"])
            self.assertAlmostEqual(num("callback")-num("display"), num("callback_display"), places=4)
            self.assertAlmostEqual(num("display")-num("read_end"), num("read_marker"), places=4)
            self.assertAlmostEqual(num("read_end")-num("view_start"),
                                   num("combined")+num("switch"), places=4)
            if row["phase"] == "cold":
                self.assertEqual(row["post_us"], "")
                self.assertEqual(row["total_us"], "")
            else:
                self.assertAlmostEqual(num("total"), num("display")-num("post"), places=4)
                self.assertAlmostEqual(num("total"), sum(num(k) for k in
                    ("post_view", "view", "switch", "read", "read_marker")))

    def test_future_display_label(self):
        event = records(RAW, "first")[0]
        last = event["clicks"][-1][0]
        last[4] = last[6] + 10000
        rows, _ = timeline(event)
        n, d = event["ready"][:2]
        self.assertAlmostEqual(rows[-1][-1], -10000*n/d/1000)

    def test_clock_and_state_rejections(self):
        event = records(RAW, "first")[0]
        for field in range(14):
            with self.subTest(draw_field=field):
                trial = copy.deepcopy(event)
                log = trial["clicks"][-1][1][0]
                log[field] = -1
                trial["all"][-1] = log
                with self.assertRaises(AssertionError):
                    timeline(trial)
        for field in range(9):
            with self.subTest(receipt_field=field):
                trial = copy.deepcopy(event)
                trial["clicks"][-1][0][field] = -1
                with self.assertRaises(AssertionError):
                    timeline(trial)
        for field in range(5):
            with self.subTest(timebase_field=field):
                trial = copy.deepcopy(event)
                trial["ready"][field] *= 2
                with self.assertRaises(AssertionError):
                    timeline(trial)
        trial = copy.deepcopy(event)
        trial["clicks"][4][0][1] += 10**9
        with self.assertRaises(AssertionError):
            timeline(trial)

    def test_missing_or_duplicate(self):
        event = records(RAW, "second")[0]
        for case in ("missing", "extra", "duplicate", "position", "exit", "arm", "shuffle"):
            trial = copy.deepcopy(event)
            with self.subTest(case=case):
                if case == "missing":
                    trial["clicks"].pop()
                elif case == "extra":
                    trial["all"].append(trial["all"][-1])
                elif case == "duplicate":
                    click = trial["clicks"][-1][1]
                    click.extend(click)
                elif case == "position":
                    trial["point"][0] = 0
                elif case == "exit":
                    trial["exit_before_stop"] = 0
                elif case == "shuffle":
                    trial["clicks"].reverse()
                else:
                    trial["first"] = "B" if trial["first"] == "A" else "A"
                with self.assertRaises((AssertionError, ValueError)):
                    timeline(trial)

    def test_deltas_from_raw_ticks(self):
        for event in records(RAW, "first") + records(RAW, "second"):
            rows, clocks = timeline(event)
            self.assertEqual(len(clocks), 2*29 + 2*27 + 2)
            pairs = matched(rows, "total")
            self.assertEqual(sorted(i for p in pairs for i in p[3:5]), list(range(4, 28)))
            for pair in pairs:
                a, b = pair[3:5]
                self.assertEqual(abs(a-b), 2)
                self.assertEqual(rows[a][3] + rows[b][3], "AB")
                self.assertEqual(rows[a][4], rows[b][4])
                first, second = (event["clicks"][i-1][0] for i in (a, b))
                delta = (first[4]-first[2]) - (second[4]-second[2])
                num, den = event["ready"][:2]
                self.assertAlmostEqual(pair[-2], delta*num/den/1000)

    def test_standalone_zip(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root/"kit.zip", "w") as z:
                for folder in (HERE, RAW):
                    for file in folder.iterdir():
                        if file.is_file():
                            z.write(file, file.relative_to(HERE.parent))
            with ZipFile(root/"kit.zip") as z:
                z.extractall(root)
            cmd = [sys.executable, "-IB", "reader-display/report.py"]
            subprocess.run(cmd, cwd=root, check=True, timeout=15)
            for name in [*regenerate(RAW), "pilot.jsonl", "first.jsonl", "second.jsonl",
                         "payload.sha256", "sources.json.gz"]:
                with self.subTest(name=name):
                    path = root/"raw/reader-display"/name
                    raw = path.read_bytes()
                    if name.endswith(".jsonl"):
                        rows = raw.splitlines()
                        rows[0], rows[1] = rows[1], rows[0]
                        path.write_bytes(b"\n".join(rows)+b"\n")
                    else:
                        path.write_bytes(raw[1:])
                    result = subprocess.run(cmd, cwd=root, capture_output=True, timeout=15)
                    self.assertNotEqual(result.returncode, 0)
                    path.write_bytes(raw)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
