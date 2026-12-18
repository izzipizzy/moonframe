"""Offline evidence checks, including independent replay from a minimal ZIP."""
import copy
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, regenerate, records, samples


class ReaderHosts(unittest.TestCase):
    def test_replay(self):
        tables = regenerate(RAW)
        for name, data in tables.items():
            self.assertEqual((RAW / name).read_text(), data)

    def test_reject_bad_draw(self):
        event = records(RAW, "first")[0]
        self.assertEqual(len(samples(event)), 13)
        for case in ["nodes", "diagnostics", "time", "duplicate", "missing", "warm", "window"]:
            with self.subTest(case=case):
                sample = copy.deepcopy(event)
                click = sample["clicks"][-1]
                if case == "duplicate":
                    click[2].extend(copy.deepcopy(click[2]))
                elif case == "missing":
                    sample["clicks"].pop()
                elif case == "warm":
                    click[1] = click[0]
                elif case == "window":
                    sample["point"] = [1, 1]
                else:
                    index = {"nodes": 0, "diagnostics": 1, "time": 3}[case]
                    click[2][0][index] = 1 if index == 1 else 0
                    sample["all"][-1] = click[2][0]
                with self.assertRaises((AssertionError, ValueError)):
                    samples(sample)

    def test_zip_and_drift(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root / "reader.zip", "w") as z:
                for folder in [HERE, RAW]:
                    for path in folder.iterdir():
                        if path.is_file():
                            z.write(path, path.relative_to(HERE.parent))
            with ZipFile(root / "reader.zip") as z:
                z.extractall(root)
            args = [sys.executable, "-IB", "reader-hosts/report.py"]
            subprocess.run(args, cwd=root, check=True, timeout=20)
            for name in ["samples.csv", "pairs.csv", "first.jsonl", "payload.sha256"]:
                with self.subTest(file=name):
                    file = root / "raw/reader-hosts" / name
                    old = file.read_text()
                    if name.endswith(".jsonl"):
                        rows = old.splitlines()
                        rows[0], rows[1] = rows[1], rows[0]
                        file.write_text("\n".join(rows) + "\n")
                    else:
                        file.write_text(old[1:])
                    bad = subprocess.run(args, cwd=root, capture_output=True, timeout=20)
                    self.assertNotEqual(bad.returncode, 0)
                    file.write_text(old)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
