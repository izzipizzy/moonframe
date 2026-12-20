"""Run fresh processes. Never read profiles or time a renderer."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from stage import ROOT, HERE, TEST, CAP
from instrument import INSTRUMENTED
from candidate import candidate, diff

DIR = HERE.parent / "raw/replay-stages"
MAIN = "dense-96-4"
ABBA = ["serial", "paired", "paired", "serial"]
ENTRY = "replay_stages"
SHARED = [
    "Cargo.toml", "Cargo.lock", "crates/moonframe-providers/Cargo.toml",
    "crates/moonframe-core/src/component.rs", CAP + "/collect/budget.rs",
    "crates/moonframe/examples/review/controller.rs", "crates/moonframe/examples/review/scale.rs",
    "app/style.luau", "app/components/conversation-list.luau", "app/components/avatar.luau",
    "app/components/count-bubble.luau",
]


def sequence():
    for case, arms in [(MAIN, ABBA + ["paired", "serial", "serial", "paired"]),
                       ("dense-8-4", ABBA), ("dense-96-1", ABBA)]:
        for n, arm in enumerate(arms, 1):
            yield case, n, arm


def sha(data):
    return hashlib.sha256(data).hexdigest()


def inputs(work):
    project = work / "project"
    original = (HERE / "candidate.patch").read_text()
    assert original == diff()
    records = {}
    for k, (before, after) in candidate().items():
        assert (work / "checks" / k).read_text() == after
        records["base/" + k] = before
        records["clean/" + k] = after
    for k in INSTRUMENTED:
        records["probe/" + k] = (project / k).read_text()
        if "clean/" + k not in records:
            records["clean/" + k] = (ROOT / k).read_text()
    for k in SHARED:
        data = (ROOT / k).read_text()
        assert (project / k).read_text() == data
        records[k] = data
    records["worker.rs"] = (project / TEST).read_text()
    assert records["worker.rs"] == (HERE / "worker.rs").read_text()
    records["candidate.patch"] = original
    return records


def measure(binary, case, n, arm):
    command = ["/usr/bin/time", "-l", binary, "--exact", ENTRY, "--nocapture", "--test-threads=1"]
    env = dict(os.environ, MF_REVIEW_SCALE=case, MF_REPLAY=arm)
    before = os.getloadavg()
    start = time.monotonic()
    try:
        p = subprocess.run(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           cwd=ROOT, timeout=14)
        code, output = p.returncode, p.stdout
    except subprocess.TimeoutExpired as exc:
        code, output = 124, exc.stdout or b""
    elapsed = time.monotonic() - start
    text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
    for path in (binary.parent, binary.parent.resolve()):
        text = text.replace(str(path), "<scratch>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    return dict(case=case, run=n, arm=arm, code=code, output=text, elapsed_s=elapsed,
                start_load=before, end_load=os.getloadavg())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--directory", type=Path, default=DIR)
    args = parser.parse_args()
    work = args.work
    if not __debug__ or not (work / "live.go").exists():
        raise SystemExit("enable assertions and wait for live.go")
    files = inputs(work)
    binary = work / "worker"
    with (args.directory / "sources.json.gz").open("xb") as out:
        out.write(gzip.compress(json.dumps(files).encode(), mtime=0))
    header = dict(test=ENTRY, binary=sha(binary.read_bytes()),
                  inputs={k: sha(v.encode()) for k, v in files.items()})
    with (args.directory / "runs.jsonl").open("x") as out:
        print(json.dumps(header), file=out, flush=True)
        for key in sequence():
            event = measure(binary, *key)
            print(json.dumps(event), file=out, flush=True)
            print(*key, event["code"], event["elapsed_s"], flush=True)
            if event["code"]:
                raise SystemExit("worker journey failed")


if __name__ == "__main__":
    main()
