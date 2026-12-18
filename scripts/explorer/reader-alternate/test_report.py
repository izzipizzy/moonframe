"""Offline evidence rejection and reconstruction from a standalone ZIP."""
import copy
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, matched, regenerate, records, samples


class Alternate(unittest.TestCase):
    def test_tables(self):
        for name, text in regenerate(RAW).items():
            self.assertEqual((RAW / name).read_text(), text)

    def test_reject_bad_clock_state_arm_and_count(self):
        event = records(RAW, "first")[0]
        for index, bad in enumerate((1, 1, 0, -1, 0, 2, 95, 1)):
            with self.subTest(field=index):
                trial = copy.deepcopy(event)
                trial["clicks"][-1][2][0][index] = bad
                trial["all"][-1][index] = bad
                with self.assertRaises(AssertionError):
                    samples(trial)
        trial = copy.deepcopy(event)
        trial["first"] = "B"
        with self.assertRaises(AssertionError):
            samples(trial)

    def test_reject_click_and_shutdown_drift(self):
        event = records(RAW, "first")[1]
        for case in ["missing", "duplicate", "receipt", "initial", "exit", "extra", "point"]:
            with self.subTest(case=case):
                trial = copy.deepcopy(event)
                click = trial["clicks"][-1]
                if case == "missing":
                    trial["clicks"].pop()
                elif case == "duplicate":
                    click[2].extend(copy.deepcopy(click[2]))
                elif case == "receipt":
                    click[1] = click[0]
                elif case == "initial":
                    trial["initial"].pop()
                elif case == "exit":
                    trial["exit_before_stop"] = 0
                elif case == "extra":
                    trial["all"].append(trial["all"][-1])
                elif case == "point":
                    trial["point"][0] = 0
                with self.assertRaises((AssertionError, ValueError)):
                    samples(trial)

    def test_same_selection_and_absolute_deltas(self):
        for event in records(RAW, "first"):
            rows = samples(event)
            pairs = matched(rows, "combined")
            self.assertEqual(len(pairs), 12)
            self.assertEqual(sorted(i for p in pairs for i in p[3:5]), list(range(4, 28)))
            for pair in pairs:
                a, b = pair[3:5]
                self.assertEqual(abs(a-b), 2)
                self.assertEqual(rows[a][3], "A")
                self.assertEqual(rows[b][3], "B")
                self.assertEqual(rows[a][4], rows[b][4])
                trace = event["all"]
                old, new = (sum(trace[i+1][2:4]) for i in (a, b))
                self.assertAlmostEqual(pair[-2], (old-new)/1000)
                self.assertAlmostEqual(pair[-1], 100*(1-new/old))

    def test_zip(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root / "alternate.zip", "w") as archive:
                for folder in [HERE, RAW]:
                    for path in folder.iterdir():
                        if path.is_file():
                            archive.write(path, path.relative_to(HERE.parent))
            with ZipFile(root / "alternate.zip") as archive:
                archive.extractall(root)
            command = [sys.executable, "-IB", "reader-alternate/report.py"]
            subprocess.run(command, cwd=root, check=True, timeout=20)
            for name in ["samples.csv", "launches.csv", "summary.csv", "pairs.csv", "first.jsonl",
                         "second.jsonl", "pilot.jsonl", "payload.sha256", "sources.json.gz"]:
                with self.subTest(changed=name):
                    path = root / "raw/reader-alternate" / name
                    original = path.read_bytes()
                    if name.endswith(".jsonl"):
                        rows = original.splitlines()
                        rows[0], rows[1] = rows[1], rows[0]
                        path.write_bytes(b"\n".join(rows) + b"\n")
                    else:
                        path.write_bytes(original[1:])
                    result = subprocess.run(command, cwd=root, capture_output=True, timeout=20)
                    self.assertNotEqual(result.returncode, 0)
                    path.write_bytes(original)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
