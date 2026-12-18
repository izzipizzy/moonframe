"""Verify archived harness output and reconstruct both tables without Rust."""
from collections import Counter
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
ARMS = ("stock", "gesture", "overlap", "both", "fixed", "fixed_both")
TARGETS = ("lib", "action_macros", "eq_hash", "animation", "image", "image_gallery",
           "input", "testing", "view_example", "doc")
OUTCOMES = ("ok", "FAILED", "ignored")


def require(ok, context):
    if not ok:
        raise ValueError(context)


def read_target(raw, arm, target, status):
    key = f"{arm}/{target}"
    listing = (raw / f"{key}.list.log").read_text()
    log = (raw / f"{key}.log").read_text()
    names = re.findall(r"^(.+): test$", listing, re.M)
    results = re.findall(r"^test (.+?)(?: - should panic)? \.\.\. (ok|FAILED|ignored)(?:, .*)?$", log, re.M)
    require(names and len(set(names)) == len(names), key + " duplicate or empty list")
    require(Counter(names) == Counter(name for name, _ in results), key + " coverage")
    count = len(names)
    require(f"{count} test{'s' if count != 1 else ''}, 0 benchmarks" in listing, key + " list total")
    require(re.findall(r"^running (\d+) tests?$", log, re.M) == [str(count)], key + " start")
    passed, failed, ignored = (sum(x == kind for _, x in results) for kind in OUTCOMES)
    total = f"{passed} passed; {failed} failed; {ignored} ignored; 0 measured; 0 filtered out;"
    require(total in log and (status == 0) == (failed == 0), key + " summary")
    return dict(results)


def table(rows):
    stream = io.StringIO()
    csv.writer(stream, lineterminator="\n").writerows(rows)
    return stream.getvalue().encode()


def tables(raw):
    cases = [["arm", "target", "test", "origin", "outcome"]]
    summary = [["arm", "target", "upstream", "passed", "failed", "ignored", "added",
                "added_passed", "added_failed", "added_ignored", "exit_code"]]
    inventory = {}
    for arm in ARMS:
        exits = json.loads((raw / arm / "exit.json").read_text())
        require(set(exits) == set(TARGETS), arm + " target set")
        for target in TARGETS:
            outcomes = read_target(raw, arm, target, exits[target])
            inventory[arm, target] = outcomes
            stock = inventory["stock", target]
            expected = stock.copy()
            if arm in ("gesture", "both") and target == "lib":
                conflict = "elements::div::tests::keyboard_activation_does_not_distinguish_space_and_enter"
                require(stock[conflict] == "ok", conflict)
                expected[conflict] = "FAILED"
            require(expected.items() <= outcomes.items(), (arm, target, "upstream outcome changed",
                                                            expected.items() - outcomes.items()))
            added = outcomes.keys() - stock.keys()
            if target != "lib":
                require(not added, (arm, target, added))
            elif arm in ("both", "fixed_both"):
                base = "fixed" if arm == "fixed_both" else "gesture"
                combined = inventory[base, target].copy()
                combined.update({n: v for n, v in inventory["overlap", target].items() if n not in stock})
                require(combined == outcomes, "combined coverage or outcomes differ")
            elif arm != "stock":
                prefix = "elements::div::bindings::" if arm != "overlap" else "window::a11y::debug::"
                require(added and all(n.startswith(prefix) for n in added), arm + " additions")
            require(all(outcomes[n] == "ok" for n in added), arm + " added test failure")
            for name, result in sorted(outcomes.items()):
                origin = "upstream" if name in stock else (
                    "gesture" if name.startswith("elements::div::bindings::") else "overlap")
                if origin == "gesture" and arm.startswith("fixed") and name not in inventory["gesture", target]:
                    origin = "correction"
                cases.append([arm, target, name, origin, result])
            counts = [sum(outcomes[n] == kind for n in group)
                      for group in (stock, added) for kind in OUTCOMES]
            summary.append([arm, target, len(stock), *counts[:3], len(added),
                            *counts[3:], exits[target]])
    bindings = {}
    for arm in ("gesture", "both", "fixed", "fixed_both"):
        text = (raw / arm / "bindings.log").read_text()
        rows = re.findall(r"BIND (\w+) (\S+ \S+ \S+ \S+) (\S+) (\S+)", text)
        bindings[arm] = {name: (event, got) for name, event, want, got in rows if want == got}
        tested = {n.split("::")[-1] for n in inventory[arm, "lib"] if "::bindings::" in n}
        require(len(rows) == len(tested) and bindings[arm].keys() == tested, arm + " binding checks")
    require(bindings["both"] == bindings["gesture"] and bindings["fixed_both"] == bindings["fixed"],
            "overlap changed observed callbacks")
    original, fixed = bindings["gesture"], bindings["fixed"]
    require(original.keys() <= fixed.keys(), "lost gesture cases")
    require({n for n in original if original[n] != fixed[n]} == {"mismatched_key"}, "callback delta")
    require(original["mismatched_key"] == ("cross_key C C C", "none")
            and fixed["mismatched_key"] == ("cross_key C C C", "click-new"), "activation contract")
    return {"summary.csv": table(summary), "cases.csv": table(cases)}


def manifest(raw):
    paths = sorted(p for p in raw.rglob("*") if p.is_file()
                   and p.name != "checksums.sha256" and not p.name.startswith("."))
    return "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(raw)}\n"
                   for p in paths).encode()


def verify(raw):
    for name, data in tables(raw).items():
        require((raw / name).read_bytes() == data, name + " reconstruction")
    inputs = json.loads((raw / "inputs.json").read_text())
    trees = inputs["trees"]
    require(trees["stock"] == trees["registry"] == trees["archive"], "stock source")
    require(trees["both"] == trees["reverse"], "patch order")
    require(trees["fixed_both"] == trees["fixed_reverse"], "corrected patch order")
    require(len(set(trees[a] for a in ARMS)) == len(ARMS), "distinct trees")
    require(len(set(inputs["headless"].values())) == 1, "example consistency")
    for name, digest in inputs["kit"].items():
        path = HERE.parent / name
        if path.exists():
            require(hashlib.sha256(path.read_bytes()).hexdigest() == digest, name)
    require((raw / "checksums.sha256").read_bytes() == manifest(raw), "checksum mismatch")
    print("PASS: lists, outcomes, patch union, inputs, both CSVs and evidence hashes")


if __name__ == "__main__":
    verify(Path(sys.argv[1]) if len(sys.argv) > 1 else RAW)
