"""Prepare isolated tab tasks and score a frozen first submission."""

import argparse
import difflib
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
RECORD = HERE.parents[1] / "raw/authoring/tabs-attempts-v1.json"
RUNNER = ROOT / "target/debug/examples/tab_actions"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def starter(arm):
    # The demo now grants inspection of a named argument. Reproduce the
    # original author inputs independently of changes to the live demo.
    attempt = json.loads(RECORD.read_text())["attempts"][arm]
    if digest(attempt["starter"].encode()) != attempt["starter_sha256"]:
        raise ValueError("unexpected tab starter")
    return attempt["starter"]


def support():
    files = json.loads(RECORD.read_text())["support"]
    return {name: files[name].encode() for name in ("TASK.md", "tabs.luau", "segmented.luau", ".luaurc")}


def check(directory, before, lsp):
    files = support()
    for name, data in files.items():
        path = directory / name
        if path.is_symlink() or path.read_bytes() != data:
            raise ValueError(f"support file changed: {name}")
    for name in ("main.luau", "NOTES.md"):
        if (directory / name).is_symlink():
            raise ValueError(f"unexpected link: {name}")
    submitted = (directory / "main.luau").read_bytes()
    notes = directory / "NOTES.md"
    explanation = notes.read_text().strip() if notes.exists() else ""
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as folder:
        project = Path(folder)
        for name, data in files.items():
            (project / name).write_bytes(data)
        main = project / "main.luau"
        main.write_bytes(submitted)
        runtime = subprocess.run([RUNNER, main], capture_output=True, text=True, timeout=15)
        strict = subprocess.run(
            [sys.executable, "-I", "scripts/luau-types.py", lsp.resolve(), project],
            cwd=ROOT, capture_output=True, text=True, timeout=30,
        )
    return {
        "starter_sha256": digest(before.encode()),
        "submission_sha256": digest(submitted),
        "starter_bytes": len(before.encode()),
        "submission_bytes": len(submitted),
        "diff": "".join(difflib.unified_diff(
            before.splitlines(True), submitted.decode().splitlines(True), "starter", "submission"
        )),
        "notes": explanation,
        "runtime": json.loads(runtime.stdout) if not runtime.returncode else runtime.stderr,
        "diagnostics": (strict.stdout + strict.stderr).splitlines(),
        "passed": bool(explanation) and not (runtime.returncode or strict.returncode),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["prepare", "check"])
    parser.add_argument("arm", choices=["ordinary", "declarative"])
    parser.add_argument("directory", type=Path)
    parser.add_argument("--lsp", type=Path, default=ROOT / "target/tools/luau-lsp-1.70.1/luau-lsp")
    args = parser.parse_args()
    source = starter(args.arm)
    if args.command == "prepare":
        args.directory.mkdir()
        for name, data in support().items():
            (args.directory / name).write_bytes(data)
        (args.directory / "main.luau").write_text(source)
        return 0
    report = check(args.directory, source, args.lsp)
    print(json.dumps({"arm": args.arm, **report}, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
