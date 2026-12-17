"""Collect fresh processes from one GPUI or Rune test binary in a new file."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time


ROOT = Path(__file__).resolve().parents[3]
CAPTURE = "crates/moonframe-core/src/workspace/capture"
SOURCES = [
    "app/style.luau",
    "app/components/conversation-list.luau",
    "app/components/count-bubble.luau",
    "app/components/avatar.luau",
    "crates/moonframe/examples/review/controller.rs",
    "crates/moonframe/examples/review/scale.rs",
    "crates/moonframe/src/e2e/inbox/scale.rs",
    "crates/moonframe-rune/src/tests/inbox/scale.rs",
    "crates/moonframe-providers/src/window_agent/host.rs",
    "crates/moonframe-providers/src/window_agent/proposal/module.rs",
    "scripts/explorer/review-scale/record.py",
    CAPTURE + ".rs",
] + [
    f"{CAPTURE}/{name}.rs" for name in
    ("collect", "portable", "edit", "replay", "edit/worker", "edit/library", "edit/library/job")
]

CASES = ["dense-8-1", "dense-96-1", "dense-96-4",
         "virtual-96-1", "virtual-1024-1", "virtual-1024-4"]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sources():
    return {name: (ROOT / name).read_text() for name in SOURCES}


def test_name(renderer):
    prefix = "tests" if renderer == "rune" else "e2e"
    return f"{prefix}::inbox::scale::review_scale"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renderer", choices=("gpui", "rune"))
    parser.add_argument("arm")
    parser.add_argument("binary", type=Path)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--cases", nargs="+", default=CASES)
    parser.add_argument("--repeat", type=int, default=2)
    args = parser.parse_args()
    files = sources()
    stem = f"{args.arm}-{args.renderer}"
    with (args.directory / f"{stem}.json.gz").open("xb") as out:
        out.write(gzip.compress(json.dumps(files, ensure_ascii=False).encode(), mtime=0))
    test = test_name(args.renderer)
    record = dict(renderer=args.renderer, arm=args.arm, test=test, binary=sha(args.binary.read_bytes()),
                  inputs={k: sha(v.encode()) for k, v in files.items()})
    failed = 0
    with (args.directory / f"{stem}.jsonl").open("x") as out:
        print(json.dumps(record), file=out, flush=True)
        for index in range(1, args.repeat + 1):
            for case in (args.cases if index % 2 else reversed(args.cases)):
                start = time.monotonic()
                try:
                    run = subprocess.run([args.binary.resolve(), "--exact", test, "--ignored",
                                          "--nocapture", "--test-threads=1"], cwd=ROOT,
                                         env=dict(os.environ, MF_REVIEW_SCALE=case),
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=18)
                    code, output = run.returncode, run.stdout
                except subprocess.TimeoutExpired as exc:
                    code, output = 124, exc.stdout or b""
                text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
                text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
                row = dict(case=case, run=index, code=code, output=text,
                           elapsed_s=time.monotonic() - start)
                print(json.dumps(row), file=out, flush=True)
                if code or "1 passed" not in text:
                    failed += 1
                    print(case, text[-900:], flush=True)
                else:
                    print(case, index, re.findall(r"review_timing .*", text)[0], flush=True)
    if failed:
        raise SystemExit(f"{failed} journeys failed")


if __name__ == "__main__":
    main()
