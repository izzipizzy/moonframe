"""Corrupt copies of genuine recordings in memory, keeping historical inputs immutable."""
from collections import defaultdict
import json
import unittest

from verify import ROOT, check, summary, verify


DIRECTORY = ROOT / "scripts/explorer/raw/second-review"


class ReviewEvidence(unittest.TestCase):
    def test_snapshot_reproduces_summary(self):
        self.assertEqual(summary(verify(DIRECTORY, snapshot=True)),
                         (DIRECTORY / "summary.csv").read_text())

    def test_reject_changed_evidence(self):
        for host in ("gpui", "rune"):
            data = json.loads((DIRECTORY / f"{host}-1.json").read_text())
            inbox = next(run for run in data["runs"] if run["app"] == "inbox")
            for old, new in (
                ("review stale 2", "review written 2"),
                ("component-wide draft prefix", "selected draft"),
                ("review loaded applied", "review reload unverified"),
                ("review_timing id=4", "review_timing id=3"),
                ('"selected":"4"', '"selected":"2"'),
                ("review ready 4 undo", "review ready 3 undo"),
            ):
                with self.subTest(host=host, field=old):
                    self.assertIn(old, inbox["output"])
                    altered = dict(inbox, output=inbox["output"].replace(old, new))
                    with self.assertRaises(AssertionError):
                        check(altered, host, defaultdict(list))


if __name__ == "__main__":
    unittest.main()
