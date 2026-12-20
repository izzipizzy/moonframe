"""Run the actual Inbox and Cairn test windows from the same test binary."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time


ROOT = Path(__file__).resolve().parents[3]
APP = "crates/moonframe-app/examples/window_agent"
EXAMPLES = "crates/moonframe/examples"
SOURCES = [
    "examples/cairn/style.luau", "examples/cairn/mods/palette/main.luau",
    "app/style.luau", f"{APP}/main.luau", f"{APP}/mods/inbox/main.luau",
    "crates/moonframe-core/src/workspace/capture/edit/library/job.rs",
    "crates/moonframe-providers/src/window_agent/host.rs",
    "crates/moonframe-providers/src/window_agent/proposal/module.rs",
    "scripts/explorer/second-review/record.py",
    f"{EXAMPLES}/cairn_review/main.luau", f"{EXAMPLES}/cairn_review/run.rs",
] + [
    f"app/components/{name}.luau" for name in
    ("command-palette", "icon-button", "kbd", "key-hints", "nav-buttons",
     "status-bar", "tabs", "title-bar", "conversation-list", "avatar", "count-bubble")
] + [
    f"crates/{host}/{area}/interactive.rs"
    for host in ("moonframe/src/e2e", "moonframe-rune/src/tests")
    for area in ("inbox", "command_palette")
] + [
    f"crates/{host}/examples/{app}_review.rs"
    for host in ("moonframe", "moonframe-rune") for app in ("inbox", "cairn")
] + [
    f"{EXAMPLES}/{app}_review/{part}.rs"
    for app in ("inbox", "cairn") for part in ("console", "harness")
] + [f"{EXAMPLES}/review/{part}.rs" for part in ("controller", "stream", "run")]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sources():
    return {name: (ROOT / name).read_text() for name in SOURCES}


def test_name(host, app):
    prefix = "tests" if host == "rune" else "e2e"
    area = "inbox" if app == "inbox" else "command_palette::journey"
    return f"{prefix}::{area}::interactive::interactive_review"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renderer", choices=("gpui", "rune"))
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cairn-first", action="store_true")
    parser.add_argument("--snapshot", type=Path)
    args = parser.parse_args()
    files = sources()
    if args.snapshot:
        with args.snapshot.open("xb") as out:
            out.write(gzip.compress(json.dumps(files, ensure_ascii=False).encode(), mtime=0))
    record = dict(renderer=args.renderer, binary=sha(args.binary.read_bytes()),
                  inputs={k: sha(v.encode()) for k, v in files.items()}, runs=[])
    order = ("cairn", "inbox") if args.cairn_first else ("inbox", "cairn")
    with args.output.open("x") as out:
        for app in order:
            test = test_name(args.renderer, app)
            start = time.monotonic()
            try:
                run = subprocess.run([args.binary.resolve(), "--exact", test, "--nocapture",
                                      "--test-threads=1"], cwd=ROOT, stdout=subprocess.PIPE,
                                     stderr=subprocess.STDOUT, timeout=40)
                code, output = run.returncode, run.stdout
            except subprocess.TimeoutExpired as exc:
                code, output = 124, exc.stdout or b""
            text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
            text = re.sub(r"(?:/private)?/var/folders/[^ ]+", "<temporary>", text)
            record["runs"].append(dict(test=test, app=app, code=code, output=text,
                                       elapsed_s=time.monotonic() - start))
            print(app, code, text[-500:])
        json.dump(record, out, indent=2)
        out.write("\n")
    if any(row["code"] or "1 passed" not in row["output"] for row in record["runs"]):
        raise SystemExit("failed review, see recorded transcript")


if __name__ == "__main__":
    main()
