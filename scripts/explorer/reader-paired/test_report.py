"""Replay standalone, fail on timing, plan, evidence and table corruption."""
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, load, regenerate, verify_run
from record import PLANS


class Paired(unittest.TestCase):
    def test_tables(self):
        for file, data in regenerate(*load(RAW)).items():
            self.assertEqual((RAW / file).read_text(), data)

    def test_clock_and_equality(self):
        raw = load(RAW)[3][0]
        line, *rest = raw["output"].splitlines()
        for index, bad in [(0, "x"), (1, "1"), (2, "BA"), (3, "2"), (4, "1"), (5, "95"),
                           (6, "0"), (7, "-100"), (8, "0"), (9, "mismatch")]:
            with self.subTest(field=index):
                tokens = line.split()
                tokens[index] = bad
                value = "\n".join([" ".join(tokens), *rest])
                with self.assertRaises(AssertionError):
                    verify_run(dict(raw, output=value), 1, PLANS[0], 35)
        with self.assertRaises(AssertionError):
            verify_run(dict(raw, elapsed_ns=1), 1, PLANS[0], 35)

    def test_source_and_order(self):
        header, files, pilot, runs = load(RAW)
        for attempt in [runs[::-1], runs[:-1], runs + runs, [runs[0], *runs[2:]]]:
            with self.assertRaises((ValueError, AssertionError)):
                regenerate(header, files, pilot, attempt)
        for key in ["paired.rs", "prepared/fixture/main.luau",
                    "prepared/crates/moonframe-core/src/read/fields.rs"]:
            with self.assertRaises(AssertionError):
                regenerate(header, {**files, key: files[key]+"x"}, pilot, runs)

    def test_standalone_zip(self):
        with TemporaryDirectory() as d:
            root = Path(d)
            with ZipFile(root / "kit.zip", "w") as archive:
                for directory in [HERE, RAW]:
                    for path in directory.iterdir():
                        if path.is_file():
                            archive.write(path, path.relative_to(HERE.parent))
            with ZipFile(root / "kit.zip") as archive:
                archive.extractall(root)
            command = [sys.executable, "-IB", "reader-paired/report.py"]
            subprocess.run(command, cwd=root, check=True, timeout=10)
            for name in ["samples.csv", "controls.csv", "processes.csv", "summary.csv",
                         "refusals.jsonl", "runs.jsonl"]:
                with self.subTest(file=name):
                    file = root / "raw/reader-paired" / name
                    original = file.read_text()
                    file.write_text(original[:len(original)//2])
                    result = subprocess.run(command, cwd=root, capture_output=True, timeout=10)
                    self.assertNotEqual(result.returncode, 0)
                    file.write_text(original)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
