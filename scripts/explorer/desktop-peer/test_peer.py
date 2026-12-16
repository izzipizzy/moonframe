"""Exercise the recorded same-PID window and worker boundaries offline."""

from contextlib import redirect_stdout
import io
import json
import unittest

from peer_report import RAW, report, validate


class Peer(unittest.TestCase):
    def setUp(self):
        self.row = next(r for r in map(json.loads, (RAW / "second.jsonl").read_text().splitlines())
                        if r["blocked"])

    def test_campaign(self):
        with redirect_stdout(io.StringIO()):
            report()

    def test_reject_foreign_peer(self):
        self.row["windows"][3]["pid"] += 1
        with self.assertRaisesRegex(ValueError, "window change"):
            list(validate(self.row))

    def test_reject_early_release(self):
        self.row["gate"][0] = self.row["traces"][-1]["post"]
        with self.assertRaisesRegex(ValueError, "wrong release"):
            list(validate(self.row))
