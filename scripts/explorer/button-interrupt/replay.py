"""Reconstruct the comparison from the two isolated Moonframe host paths."""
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
ARMS = ("stock", "patched")
STEPS = ["seed", "down", "middle", "ready", "up", "fresh", "repeat"]
COLUMNS = "arm host input case step disabled count focus revision click".split()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    entries = [p for p in HERE.iterdir() if p.suffix in {".py",".rs",".luau",".swift",".sh"}]
    entries += [*RAW.glob("*.log"), RAW/"guest.jsonl", CSV]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(entries))


def log(name):
    return (RAW / (name + ".log")).read_text()


def headless(name):
    return [json.loads(line.split("BUTTON ",1)[1]) for line in log(name).splitlines()
            if "BUTTON " in line]


def guests():
    return [json.loads(line) for line in (RAW/"guest.jsonl").read_text().splitlines()]


def observations():
    for arm in ARMS:
        yield arm, "headless", headless(arm+"-result")
    for guest in guests():
        yield guest["arm"], "guest", [e for e in guest["events"] if "case" in e]


def report():
    text = io.StringIO()
    w = csv.writer(text, lineterminator="\n")
    w.writerow(COLUMNS)
    for arm, host, events in observations():
        for e in events:
            w.writerow([arm, host, e["input"], e["case"], e["step"], int(e["disabled"]),
                        e["count"], int(e["focus"]), e["revision"], int(e["click"])])
    return text.getvalue().encode()


class Replay(unittest.TestCase):
    def test_delivery(self):
        for arm, host, events in observations():
            self.assertEqual(len(events), 4*len(STEPS))
            for method in ("pointer", "keyboard"):
                for case in ("redraw", "interrupt"):
                    seq = [e for e in events if (e["input"],e["case"]) == (method,case)]
                    self.assertEqual([e["step"] for e in seq], STEPS)
                    start = seq[0]["count"]
                    accepted = int(case == "redraw" or arm == "stock")
                    self.assertEqual([e["count"]-start for e in seq],
                                     [0,0,0,0,accepted,accepted+1,accepted+2],
                                     (arm,host,method,case))
                    self.assertEqual([e["revision"]-seq[0]["revision"] for e in seq],
                                     [0,0,1,2,2,2,2])
                    for e in seq:
                        disabled = case == "interrupt" and e["step"] == "middle"
                        self.assertEqual((e["disabled"],e["click"],e["focus"]),
                                         (disabled,not disabled,method=="keyboard"))

    def test_native(self):
        self.assertEqual([g["arm"] for g in guests()], list(ARMS))
        for g in guests():
            self.assertEqual((g["status"],g["alive"],g["os"]), (0,True,"27.2"))
            events = g["events"]
            self.assertEqual(events[0]["step"],"start")
            self.assertEqual(events[-1]["step"],"end")
            self.assertFalse(events[0]["voiceOver"] or events[-1]["voiceOver"])
            self.assertEqual([e["status"] for e in events if e["step"]=="restore"], [0])
            count = revision = 0
            previous = 0
            for e in events:
                if "case" not in e:
                    continue
                self.assertTrue(e["same"])
                self.assertEqual(e["bounds"], [20,32,180,44])
                self.assertGreater(e["us"], previous)
                if e["step"]=="seed":
                    self.assertEqual((e["count"],e["revision"]), (count,revision))
                count,revision,previous = e["count"],e["revision"],e["us"]
            self.assertEqual((count,revision), (12 if g["arm"]=="stock" else 10,8))
        self.assertIn("private-directory-removed",log("cleanup"))

    def test_headless(self):
        ids = set()
        for arm in ARMS:
            text = log(arm+"-result")
            failed = re.findall(r"^    e2e::interrupt::(\w+)$", text, re.M)
            self.assertEqual(failed, ["keyboard_interrupt","pointer_interrupt"] if arm=="stock" else [])
            self.assertIn(f"{4-len(failed)} passed; {len(failed)} failed; 0 ignored", text)
            for e in headless(arm+"-result"):
                ids.add(e["id"])
                self.assertEqual(e["element"],'Name("shell/0/0")')
                if e["step"]=="seed":
                    self.assertEqual((e["count"],e["revision"]),(1,0))
                    last = 0
                self.assertGreater(e["frame"],last)
                last = e["frame"]
        self.assertEqual(len(ids),1)

    def test_negative_pilot(self):
        events = headless("pilot-unfocused")
        self.assertTrue(events)
        self.assertFalse(any(e["focus"] for e in events))
        self.assertEqual({e["count"] for e in events if e["input"]=="keyboard"}, {1})
        self.assertIn("0 passed; 4 failed",log("pilot-unfocused"))
        self.assertIn("unnecessary qualification",log("stock-app"))

    def test_provenance(self):
        patch, *rows = [json.loads(line) for line in log("proof").splitlines()]
        self.assertEqual(patch["changed"],["src/elements/div.rs","src/elements/div/lifecycle.rs"])
        for k in ("stock","patched","lock","patch"):
            self.assertIn(patch[k], log("stage"))
            self.assertIn(patch[k], log("restage"))
        evidence = {row["file"]:row for row in rows}
        for path, file in (("src/e2e/interrupt.rs","interrupt.rs"),("src/e2e/main.luau","main.luau"),
                           ("examples/gesture.rs","example.rs"),("src/gesture_pipe.rs","pipe.rs")):
            self.assertEqual(evidence[path]["sha256"],digest(HERE/file))
        self.assertIn(evidence["src/app.rs"]["sha256"],log("restageguest"))
        for g in guests():
            arm = g["arm"]
            self.assertEqual(g["binary"],evidence[arm]["sha256"])
            self.assertIn(g["binary"],log("payload"))
            self.assertIn(g["binary"],log("stock-app2" if arm=="stock" else "patched-app"))
            self.assertIn(evidence[arm+"-tests"]["sha256"],log(arm+"-result"))
            for name in (arm,arm+"-tests"):
                self.assertEqual(evidence[name]["registry_source"], arm=="stock")
                self.assertEqual(evidence[name]["patched_source"], arm=="patched")
        for name in ("stock","patched","app/main.luau","main.swift","run.py"):
            self.assertIn(name+": OK",log("compile"))
            self.assertIn(name+": OK",log("cleanup"))

    def test_csv(self):
        self.assertEqual(CSV.read_bytes(),report())
        with CSV.open() as f:
            self.assertEqual(len(list(csv.DictReader(f))),112)

    def test_manifest(self):
        self.assertEqual(CHECKS.read_text(),manifest())


if __name__ == "__main__":
    if sys.argv[1:]==["--record"]:
        CSV.write_bytes(report())
        CHECKS.write_text(manifest())
    else:
        unittest.main()
