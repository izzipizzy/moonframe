"""Collect one scripted journey against a debug lib-test binary, without a desktop."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
import time


ROOT = Path(__file__).resolve().parents[3]
SOURCES = [
    "examples/cairn/style.luau",
    "examples/cairn/mods/palette/main.luau",
    "crates/moonframe-core/src/workspace/capture/edit/library/job.rs",
    "crates/moonframe-providers/src/window_agent.rs",
    "crates/moonframe-providers/src/window_agent/host.rs",
    "crates/moonframe-providers/src/window_agent/proposal/module.rs",
    "crates/moonframe/examples/cairn_review.rs",
    "crates/moonframe-rune/examples/cairn_review.rs",
    "scripts/explorer/interactive-review/record.py",
] + [
    f"app/components/{part}.luau" for part in
    ("command-palette", "icon-button", "kbd", "key-hints", "nav-buttons",
     "status-bar", "tabs", "title-bar")
] + [
    f"crates/{host}/command_palette/{name}.rs"
    for host in ("moonframe/src/e2e", "moonframe-rune/src/tests")
    for name in ("interactive", "journey")
] + [
    f"crates/moonframe/examples/cairn_review/{name}"
    for name in ("console.rs", "harness.rs", "run.rs", "main.luau")
]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sources():
    return {name: (ROOT / name).read_text() for name in SOURCES}


def test_name(renderer):
    prefix = "tests" if renderer == "rune" else "e2e"
    return f"{prefix}::command_palette::journey::interactive::interactive_review"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renderer", choices=("gpui", "rune"))
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--snapshot", type=Path)
    args = parser.parse_args()
    files = sources()
    if args.snapshot:
        with args.snapshot.open("xb") as out:
            out.write(gzip.compress(json.dumps(files, ensure_ascii=False).encode(), mtime=0))
    test = test_name(args.renderer)
    record = dict(renderer=args.renderer, test=test, binary=digest(args.binary.read_bytes()),
                  inputs={k: digest(v.encode()) for k, v in files.items()})
    with args.output.open("x") as out:
        start = time.monotonic()
        try:
            run = subprocess.run([args.binary.resolve(), "--exact", test, "--nocapture",
                                  "--test-threads=1"], cwd=ROOT, stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, timeout=45)
            code, output = run.returncode, run.stdout
        except subprocess.TimeoutExpired as exc:
            code, output = 124, exc.stdout or b""
        text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
        record.update(code=code, output=text, elapsed_s=time.monotonic() - start)
        json.dump(record, out, indent=2)
        out.write("\n")
        print(text)
        if code or "1 passed" not in text:
            raise SystemExit(f"{test} failed")


if __name__ == "__main__":
    main()
