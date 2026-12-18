"""Check both workloads, the exact upstream-tested trees and all five tables."""
from collections import Counter
from functools import lru_cache
import hashlib
from itertools import permutations
import json
from pathlib import Path
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
KIT = HERE.parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(KIT / "binding-cost"))
import report
import observations as live

RAW = live.RAW
report.RAW = RAW
CHECKS = RAW / "checksums.sha256"
PATCH = "2707497e476033801ce81320bffd5a6e6ea26198efed4d30b459e5a3464fe9e9"
TREES = {
    "stock": "8dad6bdc89ec2810b91eb70a50e221346ae807b9920505b957d74c551a802eb6",
    "revised": "df86b3779261c6384562bb1c2d86297da428b3f9d5d34494172ef1bb99f77a9b",
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    files = [p for folder in (HERE, RAW) for p in folder.iterdir()
             if p.is_file() and p != CHECKS and not p.name.startswith(".")]
    return "".join(f"{digest(p)}  {p.relative_to(KIT)}\n" for p in sorted(files))


def log(name):
    return (RAW / f"{name}.log").read_text()


def hashes(name):
    return dict(re.findall(r"^(\S+) ([a-f0-9]{64})$", log(name), re.M))


@lru_cache(None)
def checksum(epoch):
    value = 0
    for cell in range(512):
        value = (31 * value + (cell * 127 + epoch * 29) % 256) % 2**64
    return value


def tables():
    return {**report.tables(), "guest.csv": live.table()}


class Replay(unittest.TestCase):
    def test_source_to_binary(self):
        proof = json.loads((RAW / "proof.json").read_text())
        self.assertEqual(proof["trees"], TREES)
        self.assertEqual(proof["inputs"]["binding-suite/gpui.patch"], PATCH)
        for name, expected in proof["inputs"].items():
            if (KIT / name).exists():
                self.assertEqual(digest(KIT / name), expected, name)
        apps = {r["arm"]: r for r in proof["guest"] if "arm" in r}
        audit = proof["dense"]
        self.assertEqual(audit["changed"], ["src/elements/div.rs", "src/elements/div/bindings.rs"])
        self.assertIn('feature="test-support"', audit["features"])
        self.assertTrue(any(p.endswith(".rlib") for p in audit["dependencies"]))
        for i, arm in enumerate(live.ARMS):
            app = apps[arm]
            library, exe = hashes(arm + "-library"), hashes(arm + "-tests")
            self.assertEqual(app["markers"], [arm])
            self.assertIn(app["sha256"], log("build-" + arm))
            self.assertEqual(app["patch"], PATCH if i else None)
            self.assertEqual(app["changed"], audit["changed"] if i else [])
            self.assertEqual(library["div.rs"], audit["div"][i])
            self.assertEqual(library["div.rs"], app["div"])
            self.assertEqual(library["gpui.patch"], PATCH)
            for file, expected in proof["cache"].items():
                self.assertEqual(library[file], expected)
            self.assertEqual(exe["dense.rs"], proof["inputs"]["binding-cost/dense.rs"])
            lib, = [key for key in library if key.endswith(".rlib")]
            self.assertEqual(library[lib], exe[lib])
        self.assertNotEqual(hashes("stock-tests")["dense"], hashes("revised-tests")["dense"])

    def test_payload(self):
        proof = json.loads((RAW / "proof.json").read_text())
        apps = {r["arm"]: r for r in proof["guest"] if "arm" in r}
        payload = {name: sha for sha, name in re.findall(r"^([a-f0-9]{64})  (\S+)$", log("guest"), re.M)}
        self.assertEqual(set(payload), {"stock", "revised", "app/main.luau", "main.swift", "run.py", "session.swift"})
        self.assertEqual(payload["app/main.luau"], proof["inputs"]["binding-window/main.luau"])
        for run in live.guests():
            arm = run["arm"]
            self.assertEqual(run["binary"], apps[arm]["sha256"])
            self.assertEqual(run["binary"], payload[arm])
            self.assertEqual(run["fixture"], payload["app/main.luau"])
            for step in ("compile", "cleanup"):
                self.assertIn(run["probe"] + "  probe", log(step))
                for name in payload:
                    self.assertIn(name + ": OK", log(step))
        self.assertEqual(payload["session.swift"], proof["inputs"]["reader-hosts/session.swift"])
        self.assertIn("restored", log("cleanup"))
        self.assertIn("private-directory-removed", log("cleanup"))
        self.assertIn("moonframe-cast suspended", log("session"))
        self.assertIn("moonframe-cast released", log("session"))

    def test_live(self):
        rows = live.guests()
        self.assertEqual([r["arm"] for r in rows], list(live.ARMS))
        for run in rows:
            with self.subTest(arm=run["arm"]):
                live.verify(self, run)

    def test_dense(self):
        for phase, pairs, warm, rounds in (("check", 12, 1, 1), ("pilot", 2, 2, 3), ("main", 24, 6, 30)):
            runs = report.launches(phase)
            self.assertEqual(len(runs), 2 * pairs)
            orders = Counter()
            for launch, row in enumerate(runs):
                pair, slot = divmod(launch, 2)
                order = ("AB", "BA", "BA", "AB")[pair % 4]
                arm = live.ARMS[order[slot] == "B"]
                self.assertEqual([row[k] for k in ("phase", "arm", "order", "pair", "offset", "warm",
                                                   "rounds", "status", "stderr", "binary")],
                                 [phase, arm, order, pair, pair // 2 % 6, warm, rounds, 0, "",
                                  hashes(arm + "-tests")["dense"]])
                text = row["stdout"]
                self.assertIn("1 passed; 0 failed", text)
                self.assertEqual(text.count("IDLE 16 0"), 2)
                for mode in ("pointer", "space"):
                    self.assertIn(f"GAP {mode} {int(arm == 'stock')} 1", text)
                prime = re.findall(r"^PRIME (\w+) (\d+) (\d+)$", text, re.M)
                self.assertCountEqual(prime, [("ordinary", "1", "0"), ("pointer", "1", "1"),
                                              ("space", "2", "1")])
                modes = tuple(x[0] for x in prime)
                if not slot:
                    expected_modes = modes
                    orders[order, modes] += 1
                self.assertEqual(modes, expected_modes)
                data = list(report.samples(row))
                self.assertEqual(len(data), 3 * (warm + rounds))
                for j, sample in enumerate(data):
                    block, index = divmod(j, warm + rounds)
                    mode = modes[block]
                    active = int(mode != "ordinary")
                    self.assertEqual([sample[k] for k in ("mode", "round", "warmup", "draws", "cells",
                                                          "prepainted", "edges", "clicks", "first_hash", "second_hash")],
                                     [mode, index, int(index < warm), 2, 1024, 1024, 2 * active, active,
                                      checksum(2 * index + 1), checksum(2 * index + 2)])
                    for field in ("first_ns", "second_ns", "down_ns", "up_ns"):
                        timed = phase != "check" and (active or field in ("first_ns", "second_ns"))
                        self.assertEqual(sample[field] > 0, bool(timed))
            if phase != "pilot":
                self.assertEqual(orders, Counter({(o, m): pairs // 12 for o in ("AB", "BA")
                                                  for m in permutations(report.MODES)}))

    def test_balance(self):
        runs = report.launches()
        counts = Counter()
        for block in report.balanced():
            a, b = block["ab_pair"], block["ba_pair"]
            self.assertEqual(abs(a - b), 1)
            self.assertEqual([runs[2*i]["order"] for i in (a, b)], ["AB", "BA"])
            self.assertEqual(runs[2*a]["offset"], runs[2*b]["offset"])
            self.assertAlmostEqual(block["delta_us"] * 2, block["ab_us"] + block["ba_us"])
            counts[block["mode"], block["metric"]] += 1
        self.assertEqual(set(counts.values()), {12})
        self.assertEqual(set(counts), set(dict(report.metrics(runs[0]))))

    def test_rebuilt_csv(self):
        for name, data in tables().items():
            self.assertEqual((RAW / name).read_bytes(), data, name)

    def test_manifest(self):
        self.assertEqual(CHECKS.read_text(), manifest())


if __name__ == "__main__":
    unittest.main()
