"""One pair of isolated scripted Cairn reviews on the same renderer binary."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[3]
CAIRN = "examples/cairn/"
COMPONENT = "app/components/command-palette.luau"
SOURCES = [
    CAIRN + f for f in ("main.luau", "style.luau", "mods/palette/main.luau")
] + [
    f"app/components/{part}.luau" for part in
    ("command-palette", "icon-button", "kbd", "key-hints", "nav-buttons",
     "status-bar", "tabs", "title-bar")
] + [
    f"crates/{host}/command_palette/{case}.rs"
    for host in ("moonframe/src/e2e", "moonframe-rune/src/tests")
    for case in ("mounted", "worker")
] + [
    "crates/moonframe-core/src/workspace/capture/edit/library/job.rs",
    "crates/moonframe-providers/src/window_agent/proposal/module.rs",
    "crates/moonframe-providers/src/window_agent/proposal/site.rs",
    "crates/moonframe/src/e2e/palette_mounted.rs",
    "crates/moonframe/src/e2e/palette_worker.rs",
    "scripts/explorer/worker-review/record.py",
]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sources():
    return {path: (ROOT / path).read_text() for path in SOURCES}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renderer", choices=("rune", "gpui"))
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--worker-first", action="store_true")
    parser.add_argument("--snapshot", type=Path)
    args = parser.parse_args()
    env = os.environ.copy()
    env.pop("MF_MOUNTED_REVIEW", None)
    binary = args.binary.resolve()
    files = sources()
    if args.snapshot:
        with args.snapshot.open("xb") as out:
            out.write(gzip.compress(json.dumps(files, ensure_ascii=False).encode(), mtime=0))
    record = dict(renderer=args.renderer, executable_sha256=sha(binary.read_bytes()),
                  inputs={k: sha(v.encode()) for k, v in files.items()}, runs=[])
    order = ["worker", "mounted"] if args.worker_first else ["mounted", "worker"]
    prefix = "tests" if args.renderer == "rune" else "e2e"
    failures = []
    with args.output.open("x") as out:
        try:
            for arm in order:
                test = f"{prefix}::command_palette::journey::{arm}::{arm}_review"
                start = time.monotonic()
                result = subprocess.run([binary, "--exact", test, "--nocapture", "--test-threads=1"],
                                        cwd=ROOT, env=env, stdout=subprocess.PIPE,
                                        stderr=subprocess.STDOUT, text=True, timeout=60)
                run = dict(test=test, arm=arm, elapsed_s=time.monotonic() - start,
                           output=result.stdout.replace(str(ROOT), "<repo>"),
                           code=result.returncode)
                record["runs"].append(run)
                print(run["output"])
                if result.returncode or "1 passed" not in result.stdout:
                    failures.append(test)
        finally:
            json.dump(record, out, indent=2)
            out.write("\n")
    if failures:
        raise SystemExit(f"Failed {failures}")


if __name__ == "__main__":
    main()
