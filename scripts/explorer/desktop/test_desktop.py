"""Replay the full guest campaign. No GUI access required."""

import json
from pathlib import Path
import tempfile
import unittest

from desktop_report import RAW, read, report


class Desktop(unittest.TestCase):
    def test_pairs(self):
        table = {tuple(row[:2]): row[2:] for row in report(RAW)}
        for host in ("gpui", "rune"):
            for metric in ("first", "near", "traffic_first", "stall_first"):
                n, low, median, p95, p99, high = table[f"{host}-active-blocked", metric]
                self.assertEqual(n, 32)
                self.assertLessEqual(low, median)
                self.assertLessEqual(median, p95)
                self.assertLessEqual(p95, p99)
                self.assertEqual(p99, high)

    def test_reject_premature_release(self):
        rows = read(RAW / "block0.jsonl")
        row = next(r for r in rows if r["stalled"])
        row["gate"][0] = row["traces"][-1]["post"]
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "builds.sha256").write_bytes((RAW / "builds.sha256").read_bytes())
            (root / "block0.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
            with self.assertRaisesRegex(ValueError, "stall ended early"):
                list(report(root))

    def test_native_delivery(self):
        rows = [r for r in read(RAW / "extras.jsonl") if "native" in r]
        self.assertEqual([r["host"] for r in rows], ["gpui", "rune"])
        for row in rows:
            self.assertEqual(row["events"], ["ascii", "accent"])


if __name__ == "__main__":
    unittest.main()
