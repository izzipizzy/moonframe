"""Verify the actual GPUI work, timing records, independent order and derived tables."""
from collections import Counter
from functools import lru_cache
from itertools import permutations
from pathlib import Path
import hashlib
import json
import re
import sys
import unittest

if sys.flags.isolated:
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from report import HERE, RAW, MODES, balanced, launches, samples, tables

CHECKS = RAW / "checksums.sha256"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    paths = [p for root in (HERE, RAW) for p in root.iterdir()
             if p.suffix in {".log", ".rs", ".py", ".jsonl", ".csv"}]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(paths))


def log(name):
    return (RAW / (name + ".log")).read_text()


def hashes(name):
    return dict(re.findall(r"^(\S+) ([a-f0-9]{64})$", log(name), re.M))


@lru_cache(maxsize=None)
def checksum(epoch):
    value = 0
    for cell in range(512):
        value = (31 * value + (cell * 127 + epoch * 29) % 256) % 2**64
    return value


class Replay(unittest.TestCase):
    def test_input_identity(self):
        audit = json.loads(log("inputs"))
        self.assertEqual(audit["changed"], ["src/elements/div.rs", "src/elements/div/bindings.rs"])
        self.assertIn('feature="test-support"', audit["features"])
        self.assertTrue(any(dep.endswith(".rlib") for dep in audit["dependencies"]))
        for i, arm in enumerate(("stock", "revised")):
            library = hashes("library-" + arm)
            test = hashes(f"tests-{arm}2")
            self.assertEqual(library["div.rs"], audit["div"][i])
            self.assertEqual(library["gpui.patch"],
                             "a75c7a89fedaed997c0539a0100be4ca5b69fa4d464db35a30409e65393609a7")
            self.assertEqual(test["dense.rs"], digest(HERE / "dense.rs"))
            lib, = [p for p in library if p.endswith(".rlib")]
            self.assertEqual(library[lib], test[lib])
        for field in ("args.json", "artifacts.jsonl"):
            self.assertEqual(hashes("library-stock")[field], hashes("library-revised")[field])
        self.assertNotEqual(hashes("tests-stock2")["dense"], hashes("tests-revised2")["dense"])

    def test_rejected_design(self):
        for arm in ("stock", "revised"):
            self.assertEqual(hashes("tests-" + arm)["dense.rs"], digest(RAW / "interleaved.rs"))
            self.assertIn("left: (3, 1536, 1536, 1)", log("smoke-" + arm))
            self.assertIn("test result: FAILED", log("smoke-" + arm))

    def check_phase(self, phase, pairs, warm, rounds):
        rows = launches(phase)
        self.assertEqual(len(rows), 2 * pairs)
        orders = Counter()
        for pair in range(pairs):
            first, second = rows[2*pair:2*pair+2]
            order = ("AB", "BA", "BA", "AB")[pair % 4]
            self.assertEqual(first["order"], order)
            self.assertEqual(second["order"], order)
            self.assertEqual([first["arm"], second["arm"]],
                             ["stock" if c == "A" else "revised" for c in order])
            prime = None
            for run in (first, second):
                arm, text = run["arm"], run["stdout"]
                self.assertEqual((run["phase"], run["pair"], run["offset"], run["warm"],
                                  run["rounds"], run["status"], run["stderr"]),
                                 (phase, pair, pair // 2 % 6, warm, rounds, 0, ""))
                self.assertIn("1 passed; 0 failed", text)
                self.assertEqual(run["binary"], hashes(f"tests-{arm}2")["dense"])
                self.assertEqual(text.count("IDLE 16 0"), 2)
                for mode in ("pointer", "space"):
                    self.assertIn(f"GAP {mode} {int(arm == 'stock')} 1", text)
                priming = re.findall(r"^PRIME (\w+) (\d+) (\d+)$", text, re.M)
                if prime is not None:
                    self.assertEqual(priming, prime)
                prime = priming
                modes = tuple(mode for mode, _, _ in priming)
                self.assertCountEqual(modes, MODES)
                self.assertCountEqual(priming, [("ordinary", "1", "0"), ("pointer", "1", "1"),
                                                ("space", "2", "1")])
                if run is first:
                    orders[order, modes] += 1
                data = list(samples(run))
                self.assertEqual(len(data), 3 * (warm + rounds))
                for j, s in enumerate(data):
                    block, index = divmod(j, warm + rounds)
                    mode = modes[block]
                    active = int(mode != "ordinary")
                    self.assertEqual((s["mode"], s["round"], s["warmup"]),
                                     (mode, index, int(index < warm)))
                    self.assertEqual((s["draws"], s["cells"], s["prepainted"], s["edges"],
                                      s["clicks"]), (2, 1024, 1024, 2 * active, active))
                    self.assertEqual((s["first_hash"], s["second_hash"]),
                                     (checksum(2 * index + 1), checksum(2 * index + 2)))
                    for key in ("first_ns", "second_ns", "down_ns", "up_ns"):
                        timed = phase != "check" and (active or key in ("first_ns", "second_ns"))
                        self.assertEqual(s[key] > 0, bool(timed))
        if phase != "pilot":
            self.assertEqual(orders, Counter({(o, m): pairs // 12
                                              for o in ("AB", "BA") for m in permutations(MODES)}))

    def test_untimed(self):
        self.check_phase("check", 12, 1, 1)

    def test_pilot(self):
        self.check_phase("pilot", 2, 2, 3)

    def test_timed(self):
        self.check_phase("main", 24, 6, 30)

    def test_balanced_blocks(self):
        runs = launches()
        blocks = Counter()
        for row in balanced():
            ab, ba = (row[key] for key in ("ab_pair", "ba_pair"))
            self.assertEqual(abs(ab - ba), 1)
            self.assertEqual(runs[2*ab]["order"], "AB")
            self.assertEqual(runs[2*ba]["order"], "BA")
            self.assertEqual(runs[2*ab]["offset"], runs[2*ba]["offset"])
            self.assertAlmostEqual(row["delta_us"] * 2, row["ab_us"] + row["ba_us"])
            blocks[row["mode"], row["metric"]] += 1
        self.assertEqual(set(blocks.values()), {12})
        self.assertEqual(sum(blocks.values()), 132)

    def test_rebuilt_csv(self):
        for name, data in tables().items():
            self.assertEqual((RAW / name).read_bytes(), data, name)

    def test_manifest(self):
        self.assertEqual(CHECKS.read_text(), manifest())


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        for name, data in tables().items():
            (RAW / name).write_bytes(data)
        CHECKS.write_text(manifest())
    else:
        unittest.main()
