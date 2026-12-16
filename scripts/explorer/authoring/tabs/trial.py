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
DEMO = ROOT / "app/components/demos/tabs.luau"
RUNNER = ROOT / "target/debug/examples/tab_actions"
HASH = "27c841d667e67f283868ff1ab65de3278ad2ef66024b7465cccc9e05accfd3c4"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def starter(arm):
    template = DEMO.read_bytes()
    if digest(template) != HASH:
        raise ValueError("use the tab study revision to reproduce this starter")
    text = template.decode().replace(
        '\tif pinned then\n\t\treturn false, "unavailable"\n\tend\n', ""
    ).replace("can_close(pinned:", "can_close(_pinned:")
    condition = "tab.id == msg.id"
    if arm == "declarative":
        condition = "close_action(tab.id).matches(msg)"
    return text.replace("tab.id == msg.id and can_close(tab.pinned == true)", condition)


def support():
    return {
        "TASK.md": (HERE / "task.md").read_bytes(),
        "tabs.luau": (ROOT / "app/components/tabs.luau").read_bytes(),
        "segmented.luau": (ROOT / "app/components/segmented.luau").read_bytes(),
        ".luaurc": (ROOT / "app/.luaurc").read_bytes(),
    }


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
