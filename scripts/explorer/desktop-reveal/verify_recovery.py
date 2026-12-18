"""Validate the acknowledgement, reveal and guest-display observations offline."""

import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "desktop-peer"))
from peer_report import ORDER, color, require, validate
from pixel_report import crossing

RAW = ROOT / "raw/desktop-reveal"


def check_reveal(row):
    covered = row["windows"][-1]
    reveal = row["reveal"]
    final = row["revealed"]
    require(covered["front"] and not final["front"], "no change of order")
    require(all(covered[k] == final[k] for k in ("pid", "main", "peer"))
            and covered["pid"] == row["pid"] == reveal["pid"]
            and covered["main"] == reveal["coveredBy"] != covered["peer"], "foreign window")
    require(row["gate"][1] < covered["us"] < reveal["start"] < reveal["raised"],
            "not after acknowledgement")
    require(color(covered) == ("waiting" if row["blocked"] else "done"), "covered observation")
    require(len(reveal["samples"]) == 2, "missing display observation")
    previous = reveal["raised"]
    for start, end, owner, *rgb in reveal["samples"]:
        require(previous < start < end < final["us"] and owner == covered["peer"], "wrong display owner")
        require(color({"rgb": rgb}) == "done", "display not yellow")
        previous = end
    require(color(final) == "done", "window snapshot not yellow")


class Recovery(unittest.TestCase):
    def test_campaign(self):
        hashes = {name: digest for digest, name in (line.split() for line in
                  (ROOT / "raw/desktop/builds.sha256").read_text().splitlines())}
        last = 0
        for name, order in [("pilot", [arm for arm in ORDER if arm[1]]), ("paired", ORDER)]:
            rows = [json.loads(line) for line in (RAW / f"{name}.jsonl").read_text().splitlines()]
            self.assertEqual([(r["host"], r["blocked"]) for r in rows], order)
            for row in rows:
                self.assertEqual(row["sha256"], hashes[row["host"]])
                self.assertGreater(row["visible"], last)
                if name == "paired":
                    list(validate(row))
                else:
                    self.assertEqual(len(row["traces"]), 1)
                    crossing(row["traces"][0], True, picked=True)
                check_reveal(row)
                last = row["revealed"]["us"]

    def test_reject_hidden_display(self):
        row = json.loads((RAW / "paired.jsonl").read_text().splitlines()[1])
        row["reveal"]["samples"][0][3:] = [0, 0, 255]
        with self.assertRaisesRegex(ValueError, "display not yellow"):
            check_reveal(row)

    def test_reject_replacement(self):
        row = json.loads((RAW / "paired.jsonl").read_text().splitlines()[1])
        row["revealed"]["peer"] += 1
        with self.assertRaisesRegex(ValueError, "foreign window"):
            check_reveal(row)


if __name__ == "__main__":
    unittest.main()
