"""Offline replay. Only relative paths, Python standard library, and frozen inputs."""
import argparse
from collections import Counter, defaultdict
import gzip
import hashlib
import json
from pathlib import Path
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent/"raw/reader-hardware"
sys.path.insert(0, str(HERE))
from timing import parse, table, tables

TRIALS = ("pilot-manual", "pilot-link", "first-link", "first-manual", "second-manual",
          "second-link", "third-link", "third-manual", "fourth-manual", "fourth-link")
STUDIES = ("reader-submit", "reader-motion", "reader-instant")
GUEST = "study host launch acquired commits handlers zero missing positive"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def hashes(path):
    result = {}
    for line in path.read_text().splitlines():
        digest, name = line.split("  ")
        assert name not in result and len(digest) == 64
        result[name] = digest
    return result


def check_manifest(directory):
    checks = hashes(directory/"SHA256SUMS")
    assert set(checks) == {p.name for p in directory.iterdir() if p.name != "SHA256SUMS"}
    for name, digest in checks.items():
        assert sha((directory/name).read_bytes()) == digest, name


def guest_control(study, trial):
    assert trial["tagged"] and trial["complete"] and trial["exit_before_stop"] is None
    assert len(trial["metal"]) == trial["metal_lines"]
    buffers = defaultdict(dict)
    for kind, seq, at, a, b in trial["metal"]:
        assert kind in ("acquire", "request", "commit", "direct", "complete", "shown")
        assert seq > 0 and kind not in buffers[seq] and at > 0
        buffers[seq][kind] = (at, a, b)
    assert sorted(buffers) == list(range(1, len(buffers)+1))
    counts = Counter()
    for cmd in buffers.values():
        start, drawable, fmt = cmd["acquire"]
        assert fmt == 80
        if "commit" in cmd:
            tick, before, after = cmd["commit"]
            assert start <= before <= tick <= after
            if "request" in cmd:
                assert start <= cmd["request"][0] <= before
            else:
                assert trial["host"] == "gpui" and drawable == 0 and cmd["direct"][0] >= tick
            counts["commit"] += 1
        if "shown" in cmd:
            when, ident, presented_us = cmd["shown"]
            assert ident == drawable and when >= start and presented_us >= 0
            counts["positive" if presented_us else "zero"] += 1
        else:
            counts["missing"] += 1
    assert counts["positive"] == 0, "expected a historical negative control"
    return [study, trial["host"], trial["launch"], len(buffers), counts["commit"],
            len(buffers)-counts["missing"], counts["zero"], counts["missing"], counts["positive"]]


def past(directory):
    saved = hashes(directory/"inputs.sha256")
    for study in STUDIES:
        for batch, offset in [("first", 1), ("second", 5)]:
            name = f"{study}/{batch}.jsonl"
            original = gzip.decompress((directory/f"{study}-{batch}.jsonl.gz").read_bytes())
            assert sha(original) == saved[name]
            trials = [json.loads(line) for line in original.splitlines()]
            assert sorted((t["host"], t["launch"]) for t in trials) == [
                (host, n) for host in ("gpui", "rune") for n in range(offset, offset+4)]
            for trial in trials:
                yield guest_control(study, trial)


def regenerate(directory, verbose=False):
    inputs = hashes(directory/"inputs.sha256")
    for path, digest in inputs.items():
        if path.endswith(".jsonl"):
            continue
        source = directory/path if "/" not in path else HERE/Path(path).name
        if path.startswith("reader-hardware/") and path.endswith(".m"):
            source = directory/(source.stem+"-control.m")
        assert sha(source.read_bytes()) == digest, path
    runs = [parse(name, (directory/(name+".log")).read_text()) for name in TRIALS]
    result = tables(runs)
    programs = hashes(directory/"runner.sha256")
    for file, digest in programs.items():
        assert sha((HERE/file).read_bytes()) == digest
    staged = hashes(directory/"staged.sha256")
    payload = hashes(directory/"reader-submit-payload.sha256")
    expected = {k:v for k,v in payload.items() if k in ("rune", "gpui") or k.startswith("app/")}
    assert set(staged) == set(expected) | {"Probe.dylib", "Passive"}
    for name, digest in expected.items():
        assert staged[name] == digest
    build = (directory/"build-runner.log").read_text()
    for name in ("Probe.dylib", "Passive"):
        assert f"{staged[name]}  {name}" in build
    smoke = []
    for mode in ("direct", "manual", "link"):
        name = "smoke-"+mode
        smoke.append(parse(name, (directory/(name+".log")).read_text()))
    result.update({"smoke-"+name: body for name, body in tables(smoke).items()})
    # The first attempt accidentally built the new runner instead of the archived pair.
    # Verify its direct receipts as new-probe data, never include it in historical totals.
    for name in TRIALS:
        parse("smoke-"+name, (directory/f"repeat-{name}.log").read_text())
    repeat = [parse(name, (directory/f"repeat-fixed-{name}.log").read_text()) for name in TRIALS]
    result.update({"repeat-"+name: body for name, body in tables(repeat).items()})
    older = list(past(directory))
    result["guest.csv"] = table(GUEST, older)
    if verbose:
        for row in runs:
            print(*row[3][0])
        for host in ("gpui", "rune"):
            group = [row for row in older if row[1] == host]
            print("guest",host,*[sum(row[k] for row in group) for k in range(3,9)])
        for run in runs[2:]:
            assert run[3][0][-1] == 0
        for rows, index, key in [(1,5,"interval_us"),(1,6,"lead_us"),
                                 (2,4,"commit_slack_us"),(2,5,"gpu_slack_us")]:
            values = [r[index] for run in runs[2:] for r in run[rows] if r[index] != ""]
            print(key,"n median min max negative",len(values),median(values),min(values),max(values),
                  sum(x<0 for x in values))
    return result


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--directory", type=Path, default=RAW)
    args = parser.parse_args()
    if not args.write:
        check_manifest(args.directory)
    for name, text in regenerate(args.directory, True).items():
        path = args.directory/name
        if args.write and not path.exists():
            with path.open("x") as out:
                out.write(text)
        else:
            assert path.read_bytes() == text.encode(), name
        print(name, len(text.splitlines())-1)
