"""Contract tests on the real control and candidate transcripts."""
import gzip
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
report = runpy.run_path(str(HERE / "report.py"))


class Evidence(unittest.TestCase):
    def test_inventory_and_parity(self):
        counts = report["groups"]()
        self.assertGreater(counts["control"], 0)
        self.assertEqual(counts["candidate"], counts["control"] + counts["new"])

    def test_reject_actual_failure(self):
        log = report["RAW"] / "clock.log.gz"
        with self.assertRaises(ValueError):
            report["passed"](gzip.decompress(log.read_bytes()).decode())

    def test_reject_dropped_test_or_duplicate(self):
        log = report["RAW"] / "final.log.gz"
        text = gzip.decompress(log.read_bytes()).decode()
        row = next(line for line in text.splitlines() if line.startswith("test runtime::restart_tests::"))
        for changed in (text.replace(row, ""), text + "\n" + row):
            with self.assertRaises(ValueError):
                report["passed"](changed)


if __name__ == "__main__":
    unittest.main()
