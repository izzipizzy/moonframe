"""Mutate real samples in temporary directories and require rejection."""
from pathlib import Path
import shutil
import tempfile
import unittest

from study import DIR, split, verify


class BudgetStudy(unittest.TestCase):
    def test_split(self):
        raw = (DIR / "core.log").read_text()
        self.assertEqual(split(raw), (DIR / "core.csv").read_text())
        with self.assertRaises(AssertionError):
            split(raw.replace("budget_split", "missing", 1))
        with self.assertRaises(AssertionError):
            split(raw.replace("dense 96", "dense 97", 1))

    def test_host(self):
        for name, text in verify(DIR, snapshot=True).items():
            self.assertEqual(text, (DIR / name).read_text())
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            shutil.copyfile(DIR / "inputs.json.gz", tmp / "inputs.json.gz")
            raw = (DIR / "runs.jsonl").read_text()
            for src, dst in [("review stale 1", "review written 1"),
                             ("review loaded original", "review loaded applied"),
                             ("capture_ns=", "lost_ns="),
                             ('"arm": "baseline"', '"arm": "optimized"'),
                             ('"binary": "', '"binary": "0')]:
                with self.subTest(field=src):
                    self.assertIn(src, raw)
                    (tmp / "runs.jsonl").write_text(raw.replace(src, dst, 1))
                    with self.assertRaises((ValueError, AssertionError)):
                        verify(tmp, snapshot=True)


if __name__ == "__main__":
    unittest.main()
