"""Validate the original guest recordings without sending input or launching an app."""

import csv
from hashlib import sha256
from pathlib import Path
import unittest

from startup import HOSTS, RAW, campaign, phases, records

HERE = Path(__file__).resolve().parent


def manifest(name):
    return {file: digest for digest, file in
            (line.split() for line in (RAW / name).read_text().splitlines())}


class Native(unittest.TestCase):
    def test_provenance(self):
        host = manifest("host.sha256")
        guest = manifest("guest.sha256")
        for file in host.keys() - {"pilot.swift"}:
            self.assertEqual(host[file], guest[file], file)
        for path in ["app/main.luau", "app/providers/gate/worker.py", "run_native.py", "probe.swift"]:
            self.assertEqual(host[path], sha256((HERE / Path(path).name).read_bytes()).hexdigest())
        self.assertEqual(manifest("return.sha256")["return.sh"], sha256((HERE / "return.sh").read_bytes()).hexdigest())

    def test_launch(self):
        pilots = list(records("launch-pilot.jsonl"))
        self.assertEqual([r["host"] for r in pilots], list(HOSTS[:2]))
        for row in pilots:
            phases(row)
        with (HERE / "startup.csv").open() as f:
            self.assertEqual(list(csv.reader(f))[1:], [list(map(str, row)) for row in campaign()])

    def check_controls(self, row, pilot=False, us=False):
        steps = {s["step"]: s for s in row["probe"]}
        self.assertNotIn("lost-focus", steps)
        baseline = row["host"] == "rune"
        late_window = pilot and baseline
        self.assertEqual(bool(steps["first"]["nodes"]), not late_window)
        self.assertFalse(any("AXTitle" in n for n in steps["first"]["nodes"]))
        for scan in ("repeat", "blocked", "allowed"):
            roles = [(n["AXTitle"], n["role"], n["enabled"], n["press"])
                     for n in steps[scan]["nodes"] if "AXTitle" in n]
            if late_window and scan == "repeat":
                self.assertTrue(steps[scan]["nodes"])
                self.assertEqual(roles, [])
                continue
            self.assertCountEqual(roles, [
                ("Blocked sample", "AXGroup" if baseline else "AXButton", baseline, False),
                ("Allowed sample", "AXButton", True, True),
            ])
        self.assertEqual(steps["blocked"].get("result"), None if baseline else 0)
        self.assertEqual(steps["allowed"]["result"], 0)
        receipts = row["events"]
        self.assertGreaterEqual(receipts[-1][0], steps["allowed"]["us"])
        self.assertEqual(receipts[-1][1], "allowed")
        self.assertEqual([e for _, e in receipts[:4]], [{"edit": v} for v in ("a", "aé", "a", "")])
        self.assertTrue(steps["restore"]["restored"])
        self.assertEqual(steps["restore"]["status"], 0)
        if pilot:
            self.assertEqual(steps["select"]["status"], -50)
            self.assertFalse(steps["select"]["japanese"])
            self.assertEqual(len(receipts), 5)
            return
        self.assertEqual(steps["enable"]["status"], 0)
        self.assertEqual(steps["select"]["status"], 0)
        for key in ("select", *"kanji", "convert", "commit", "submit"):
            self.assertTrue(steps[key]["japanese"])
        self.assertEqual(steps["restore"]["disable"], 0)
        self.assertTrue(steps["restore"]["enabledSetRestored"])
        edited, event = receipts[4]
        word = event["edit"]
        self.assertIn(word, ("漢字", "感じ"))
        self.assertLessEqual(steps["commit"]["us"], edited)
        self.assertLess(edited, steps["submit"]["end"])
        early = edited < steps["submit"]["us"]
        expected = (["submit"] if early else []) + (["us-return"] if us else [])
        self.assertEqual(len(receipts[5:-1]), len(expected))
        for (stamp, message), key in zip(receipts[5:-1], expected):
            self.assertEqual(message, {"submit": word})
            self.assertLessEqual(steps[key]["us"], stamp)
            self.assertLess(stamp, steps[key]["end"])
        if us:
            self.assertFalse(steps["us-return"]["japanese"])
        return early

    def test_access_and_composition(self):
        for file, order in [("pilot", HOSTS[:2]), ("ime-pilot", HOSTS[2:]),
                            ("controls", HOSTS + HOSTS[::-1]), ("return", HOSTS[:1]),
                            ("return-wait", HOSTS)]:
            with self.subTest(file=file):
                rows = list(records(file + ".jsonl"))
                self.assertEqual(tuple(r["host"] for r in rows), order)
                early = [self.check_controls(row, file == "pilot", file.startswith("return"))
                         for row in rows]
                if file == "controls":
                    self.assertEqual(sum(early), 2)


if __name__ == "__main__":
    unittest.main()
