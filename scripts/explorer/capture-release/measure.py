"""Run isolated release lib-test binaries in an alternating comparison."""
import argparse
import gzip
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

from stage import ROOT, COLLECT, instrument

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "review-scale"))
from record import SOURCES, sha, test_name
from repeat import CASE, HOSTS, ORDER
from verify import parse, reports, table

DIR = HERE.parent / "raw/capture-release"
SPLIT = "workspace::capture::collect::tests::scale::split"
EXTRA = [
    "scripts/explorer/capture-release/focus.py",
    "scripts/explorer/capture-release/measure.py",
    "scripts/explorer/capture-release/test_measure.py",
    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
    "crates/moonframe-core/src/workspace/capture/collect/budget.rs",
    "crates/moonframe-core/src/workspace/capture/collect/tests/scale.rs",
    "scripts/explorer/presentation/clang", "scripts/explorer/capture-release/stage.py",
    "scripts/explorer/capture-release/build.sh", "scripts/explorer/capture-release/link-wrapper.sh",
    "scripts/explorer/review-scale/repeat.py", "scripts/explorer/review-scale/verify.py",
]


def run(work, host, arm, index):
    test = SPLIT if host == "core" else test_name(host)
    binary = work / host
    digest = sha(binary.read_bytes())
    env = dict(os.environ, MF_REVIEW_SCALE=CASE, MF_CAPTURE_BUDGET=arm)
    before = os.getloadavg()
    start = time.monotonic()
    try:
        command = [binary, "--exact", test, "--ignored", "--nocapture", "--test-threads=1"]
        result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, timeout=30)
        code, output = result.returncode, result.stdout
    except subprocess.TimeoutExpired as exc:
        code, output = 124, exc.stdout or b""
    elapsed = time.monotonic() - start
    text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
    text = text.replace(str(work), "<work>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    return dict(renderer=host, test=test, arm=arm, run=index, binary=digest, case=CASE,
                code=code, elapsed_s=elapsed, start_load=before, end_load=os.getloadavg(), output=text)


def split(text):
    assert "1 passed; 0 failed" in text and "guard=" not in text
    expected = [(layout, rows, iteration) for layout, rows in
                [("dense", 8), ("dense", 96), ("virtual", 1024)] for iteration in range(13)]
    sizes = {}
    samples = []
    records = re.findall(r"budget_split (\w+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+)", text)
    for record, key in zip(records, expected, strict=True):
        layout = record[0]
        rows, size, iteration, debug, guard, clone = map(int, record[1:])
        assert (layout, rows, iteration) == key
        assert size == sizes.setdefault((layout, rows), size) and 0 < size <= 4 * 1024 * 1024
        assert min(debug, guard, clone) > 0
        if iteration:
            samples.append([layout, rows, size, iteration, debug / 1000, guard / 1000, clone / 1000])
    return table(["layout", "rows", "bytes", "pass", "debug_us", "guard_us", "clone_us"], samples)


def sequence():
    return [("core", "split", 1)] + [(h, a, n) for h in HOSTS for a, n in ORDER]


def collect(work, directory):
    assert (work / "live.go").is_file()
    assert not (work / "perf.go").exists() or (work / "perf.release").is_file()
    inputs = {name: (ROOT / name).read_text() for name in SOURCES + EXTRA}
    inputs["selector.rs"] = (work / "project" / COLLECT).read_text()
    assert inputs["selector.rs"] == instrument(inputs[COLLECT])
    for path in ("crates/moonframe/src/e2e/inbox/scale.rs",
                 "crates/moonframe-rune/src/tests/inbox/scale.rs",
                 "crates/moonframe-core/src/workspace/capture/collect/tests/scale.rs",
                 "crates/moonframe/examples/review/scale.rs",
                 "crates/moonframe-core/src/workspace/capture/collect/budget.rs"):
        assert (work / "project" / path).read_text() == inputs[path]
    with (directory / "inputs.json.gz").open("xb") as out:
        out.write(gzip.compress(json.dumps(inputs).encode(), mtime=0))
    header = dict(inputs={k: sha(v.encode()) for k, v in inputs.items()})
    with (directory / "runs.jsonl").open("x") as out:
        print(json.dumps(header), file=out, flush=True)
        for key in sequence():
            event = run(work, *key)
            print(json.dumps(event), file=out, flush=True)
            print(*key, event["code"], event["elapsed_s"], flush=True)
            if event["code"]:
                raise SystemExit("release test failed")


def regenerate(header, events, inputs):
    assert set(inputs) == {*SOURCES, *EXTRA, "selector.rs"}
    assert header["inputs"] == {k: sha(v.encode()) for k, v in inputs.items()}
    assert inputs["selector.rs"] == instrument(inputs[COLLECT])
    assert 'lto           = "thin"' in inputs["Cargo.toml"]
    samples, processes, binaries = [], [], {}
    for event, key in zip(events, sequence(), strict=True):
        host, arm, index = key
        assert (event["renderer"], event["arm"], event["run"]) == key
        assert event["code"] == 0 and event["elapsed_s"] > 0
        assert event["case"] == CASE
        assert event["test"] == (SPLIT if host == "core" else test_name(host))
        digest = event["binary"]
        assert re.fullmatch("[0-9a-f]{64}", digest)
        assert binaries.setdefault(host, digest) == digest
        for load in (event["start_load"], event["end_load"]):
            assert len(load) == 3 and min(load) >= 0
        processes.append([host, arm, index, event["elapsed_s"], *event["start_load"],
                          *event["end_load"], digest])
        text = event["output"]
        if host == "core":
            core = split(text)
        else:
            assert re.findall(r"capture_release guard=(\w+) debug_assertions=(\w+)", text) == [(arm, "false")]
            samples.extend(parse(event, host, arm))
    assert len(set(binaries.values())) == 3
    results = reports(samples)
    results["core.csv"] = core
    results["processes.csv"] = table(
        ["renderer", "arm", "run", "elapsed_s", "start_1m", "start_5m", "start_15m",
         "end_1m", "end_5m", "end_15m", "binary_sha256"], processes)
    return results


def read(directory):
    inputs = json.loads(gzip.decompress((directory / "inputs.json.gz").read_bytes()))
    header, *events = (json.loads(line) for line in (directory / "runs.jsonl").read_text().splitlines())
    return header, events, inputs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, default=DIR)
    parser.add_argument("--record", type=Path)
    parser.add_argument("--live-inputs", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable Python assertions")
    if args.record:
        collect(args.record.resolve(), args.directory)
    header, events, inputs = read(args.directory)
    if args.live_inputs:
        assert all(inputs[p] == (ROOT / p).read_text() for p in SOURCES + EXTRA)
    for name, data in regenerate(header, events, inputs).items():
        path = args.directory / name
        if args.record:
            with path.open("x") as out:
                out.write(data)
        else:
            assert data == path.read_text()
        print(name, len(data.splitlines()) - 1, "rows verified")


if __name__ == "__main__":
    main()
