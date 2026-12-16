"""Record frozen submissions once, replay from source, or verify saved observations offline."""

import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from .score import RUNNER, cases, require, run, verify
from .trial import HERE, ROOT, TASKS, starter

RAW = HERE.parents[1] / "raw/authoring/controls-v1.json"
LSP = ROOT / "target/tools/luau-lsp-1.70.1/luau-lsp"


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def strict(folder):
    command = [sys.executable, "-I", "scripts/luau-types.py", LSP, folder]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, timeout=30)
    if result.returncode:
        raise ValueError(result.stdout + result.stderr)
    return (result.stdout + result.stderr).splitlines()


def record(folder, output):
    report = {
        "version": 1,
        "base": "e4a2ea22",
        "binary_sha256": hashlib.sha256(RUNNER.read_bytes()).hexdigest(),
        "task_sha256": digest((HERE / "task.md").read_text()),
        "feedback_rounds": 0,
        "authors": [],
    }
    for i in range(2):
        frozen = folder / f"submit{i}"
        for name in ("TASK.md", ".luaurc"):
            require((frozen / name).read_bytes() == (folder / "baseline" / str(i) / name).read_bytes(), name)
        report["authors"].append({
            "requested": (folder / f"start{i}").read_text().strip(),
            "observed_idle": (folder / f"idle{i}").read_text().strip(),
            "notes": (frozen / "NOTES.md").read_text(),
            "diagnostics": strict(frozen),
            "tasks": {},
        })
    for index, task in enumerate(TASKS):
        for i in (index % 2, 1 - index % 2):
            name = task + ".luau"
            before = (folder / "baseline" / str(i) / name).read_text()
            path = folder / f"submit{i}" / name
            require(not path.is_symlink(), name)
            source = path.read_text()
            declared = "ui.declare_action" in before
            original = run(task, folder / "baseline" / str(i) / name, declared)
            report["authors"][i]["tasks"][task] = {
                "declared": declared,
                "starter_sha256": digest(before),
                "submission": source,
                "submission_sha256": digest(source),
                "negative_controls": [r.get("failure") for r in original],
                "cases": run(task, path, declared),
            }
    check(report)
    with output.open("x") as stream:
        json.dump(report, stream, ensure_ascii=False, separators=(",", ":"))
        stream.write("\n")


def check(report):
    require(report["task_sha256"] == digest((HERE / "task.md").read_text()), "changed assignment")
    require(len(report["authors"]) == 2 and report["feedback_rounds"] == 0, "wrong cohort")
    for author in report["authors"]:
        elapsed = datetime.fromisoformat(author["observed_idle"]) - datetime.fromisoformat(author["requested"])
        require(0 < elapsed.total_seconds() <= 240 and author["notes"].strip(), "late or missing submission")
        require(not author["diagnostics"], "unexpected diagnostics")
        require(sum(item["declared"] for item in author["tasks"].values()) == 3, "unbalanced arms")
    for task in TASKS:
        pair = [author["tasks"][task] for author in report["authors"]]
        require(pair[0]["declared"] != pair[1]["declared"], task)
        for item in pair:
            declared = item["declared"]
            require(digest(starter(task, declared)) == item["starter_sha256"], "changed starter")
            require(digest(item["submission"]) == item["submission_sha256"], "changed submission")
            require(("ui.declare_action" in item["submission"]) == declared, "changed arm")
            require(any(item["negative_controls"]), f"{task} starter already passed")
            for index, (case, result) in enumerate(zip(cases(task), item["cases"], strict=True)):
                require(result["passed"], f"{task}: {result.get('failure')}")
                require(case == result["request"], "changed journey")
                verify(task, declared, index, case, result["draws"])
                require(len(result["reload_ns"]) == 5 and min(result["reload_ns"]) > 0, "reload timings")


def replay(report):
    for author in report["authors"]:
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / ".luaurc").write_bytes((ROOT / "app/.luaurc").read_bytes())
            for task, item in author["tasks"].items():
                path = folder / f"{task}.luau"
                path.write_text(item["submission"])
                fresh = run(task, path, item["declared"])
                for actual, expected in zip(fresh, item["cases"], strict=True):
                    require(actual["passed"] and actual["draws"] == expected["draws"], f"changed {task}")
            require(not strict(folder), "strict analysis")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--record", type=Path)
    group.add_argument("--replay", action="store_true")
    parser.add_argument("--file", type=Path, default=RAW)
    args = parser.parse_args()
    if args.record:
        record(args.record, args.file)
    report = json.loads(args.file.read_text())
    check(report)
    if args.replay:
        replay(report)
    print("Validated six paired tasks and fourteen interaction sequences.")


if __name__ == "__main__":
    main()
