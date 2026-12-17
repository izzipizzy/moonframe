"""Reconstruct every rendered state observation from the guest AX traces."""
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
CSV = RAW / "samples.csv"
CHECKS = RAW / "checksums.sha256"
COLUMNS = "arm case input step revision enabled count last focus bound click same".split()
ARMS = ("stock", "prior", "revised")
POINTER = ("redraw", "replace", "interrupt")
KEYBOARD = (*POINTER, "repeat", "repeat_gap", "repeat_only")
CASES = [("pointer", n) for n in POINTER] + [("keyboard", n) for n in KEYBOARD]


def log(name):
    return (RAW / (name + ".log")).read_text()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    paths = [p for root in (HERE, RAW) for p in root.iterdir()
             if p.suffix in {".log", ".rs", ".py", ".sh", ".swift", ".luau", ".jsonl", ".csv"}]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(paths))


def guests():
    return [json.loads(line) for line in (RAW / "guest.jsonl").read_text().splitlines()]


def trials():
    for run in guests():
        for kind, case in CASES:
            yield run["arm"], kind, case, [
                e for e in run["events"] if e.get("input") == kind and e.get("case") == case
            ]


def report():
    stream = io.StringIO()
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(COLUMNS)
    for run in guests():
        for event in run["events"]:
            if "case" in event:
                values = [run["arm"]] + [event[col] for col in COLUMNS[1:]]
                writer.writerow([int(v) if isinstance(v, bool) else v for v in values])
    return stream.getvalue().encode()


class Replay(unittest.TestCase):
    def test_arms_and_restoration(self):
        self.assertEqual([row["arm"] for row in guests()], list(ARMS))
        for run in guests():
            self.assertEqual(run["status"], 0)
            self.assertTrue(run["alive"])
            events = run["events"]
            self.assertEqual([e["step"] for e in events[-2:]], ["restore", "end"])
            self.assertEqual(events[-2]["status"], 0)
            self.assertTrue(events[-2]["same"] and events[-2]["keyboardSame"])
            self.assertEqual(events[0]["voiceOver"], events[-1]["voiceOver"])
            self.assertFalse(events[0]["voiceOver"])
            self.assertEqual([(e["trial"], e["flag"]) for e in events if e["step"] == "postRepeat"],
                             [("repeat", 1), ("repeat_gap", 1), ("repeat_only", 1)])
            self.assertEqual([(e["input"], e["case"]) for e in events if e["step"] == "seed"], CASES)
            self.assertTrue(all(a["us"] <= b["us"] for a, b in zip(events, events[1:])))
        self.assertIn("private-directory-removed", log("cleanup"))
        self.assertIn("moonframe-cast suspended", log("session"))
        self.assertIn("unreserved", log("session"))

    def test_identity_and_availability(self):
        for arm, kind, case, seq in trials():
            with self.subTest(arm=arm, kind=kind, case=case):
                steps = ["reset", "seed", "down", "middle", "ready"]
                if case in ("repeat", "repeat_gap"):
                    steps.append("held")
                steps.extend(["up", "fresh", "again"])
                self.assertEqual([e["step"] for e in seq], steps)
                start = 1 + 3 * CASES.index((kind, case))
                self.assertEqual([e["revision"] for e in seq],
                                 [start] * 3 + [start + 1] + [start + 2] * (len(seq) - 4))
                for e in seq:
                    self.assertTrue(e["same"])
                    self.assertEqual(e["bounds"], seq[0]["bounds"])
                    self.assertEqual(e["bounds"][2:], [180, 44])
                    if e["step"] != "reset":
                        self.assertEqual(e["focus"], kind == "keyboard")
                    gap = case in ("interrupt", "repeat_gap") and e["step"] == "middle"
                    self.assertEqual(e["enabled"], not gap)
                    self.assertEqual(e["click"], not gap)
                    changed = case in ("replace", "interrupt", "repeat_gap")
                    self.assertEqual(e["bound"], "new" if changed and e["revision"] == start+2 else "old")

    def test_delivery_and_recovery(self):
        prior = {}
        for arm, kind, case, seq in trials():
            with self.subTest(arm=arm, kind=kind, case=case):
                before = seq[0]["count"]
                self.assertEqual((before, seq[0]["last"]), prior.get(arm, (0, "none")))
                for row in seq[:-3]:
                    self.assertEqual((row["count"], row["last"]), (before, seq[0]["last"]))
                canceled = arm == "revised" and case in ("interrupt", "repeat_gap", "repeat_only")
                for i, e in enumerate(seq[-3:]):
                    delta = i + int(not canceled)
                    self.assertEqual(e["count"] - before, delta)
                    self.assertEqual(e["last"], e["bound"] if delta else seq[0]["last"])
                prior[arm] = (seq[-1]["count"], seq[-1]["last"])

    def test_aggregate(self):
        for arm in ARMS:
            groups = [seq for a, _, _, seq in trials() if a == arm]
            actual = [seq[-3]["count"] - seq[-4]["count"] for seq in groups]
            self.assertEqual(sum(actual), 5 if arm == "revised" else 9)
            for seq in groups:
                self.assertEqual(seq[-1]["count"] - seq[-3]["count"], 2)
            rows = [event for run in guests() if run["arm"] == arm
                    for event in run["events"] if "case" in event]
            self.assertEqual(rows, [e for seq in groups for e in seq])
            self.assertEqual(len({tuple(e["bounds"]) for e in rows}), 1)

    def test_builds(self):
        proof = [json.loads(line) for line in log("proof").splitlines()]
        apps = {row["arm"]: row for row in proof if "arm" in row}
        self.assertEqual(tuple(apps), ARMS)
        self.assertEqual(len({r["div"] for r in apps.values()}), len(ARMS))
        self.assertEqual(len({r["sha256"] for r in apps.values()}), len(ARMS))
        stage = log("stage")
        for arm, info in apps.items():
            self.assertEqual(info["markers"], [arm])
            self.assertIn(info["sha256"], log("build-" + arm))
            self.assertIn(info["sha256"] + "  " + arm, log("guest"))
            self.assertEqual(len(info["changed"]), 0 if arm == "stock" else 2)
        for file in ("src/render/elements.rs", "src/gesture_pipe.rs", "src/app.rs",
                     "examples/gesture.rs", "gpui", "revised-gpui"):
            self.assertIn(file + " matches", log("restage"))
        self.assertIn(apps["prior"]["patch"], stage)
        self.assertIn(apps["stock"]["div"], stage)
        self.assertEqual(apps["revised"]["patch"],
                         "a75c7a89fedaed997c0539a0100be4ca5b69fa4d464db35a30409e65393609a7")
        self.assertIn(digest(HERE / "main.luau"), log("guest"))
        self.assertIn(digest(HERE / "run.py"), log("guest"))

    def test_payload(self):
        payload = dict((name, digest_) for digest_, name in
                       re.findall(r"^([a-f0-9]{64})  (\S+)$", log("guest"), re.M))
        for run in guests():
            self.assertEqual(run["binary"], payload[run["arm"]])
            self.assertEqual(run["fixture"], payload["app/main.luau"])
            for step in ("compile", "cleanup"):
                self.assertIn(run["probe"] + "  probe", log(step))
                for name in payload:
                    self.assertIn(name + ": OK", log(step))

    def test_rebuilt_csv(self):
        self.assertEqual(report(), CSV.read_bytes())

    def test_manifest(self):
        self.assertEqual(manifest(), CHECKS.read_text())


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        CSV.write_bytes(report())
        CHECKS.write_text(manifest())
    else:
        unittest.main()
