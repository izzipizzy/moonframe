"""Coordinate the palette maintenance task. Keep this file outside author projects."""

import argparse
import difflib
import hashlib
import json
import math
import os
import platform
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
RUNNER = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/examples/palette_authoring"
ARMS = ("ordinary", "declarative")
FILE = "command-palette.luau"
BASE = "7caa4cc8f72d976399cac7c82dd59c03606da33051fd9f27a956471397db390b"
COMMON = "ff542f4e6f16ca671b629ff74acd395dd0e5c1b2f704f555e193a10563bc8256"
INLINE = 'local detail = (command.disabled and command.disabled_reason ~= "" and command.disabled_reason) or command.detail'
POLICY = 'local UNAVAILABLE = table.freeze({ prefix = "", keepDetail = false })'
DECLARED = """local detail = command.detail
            local reason = command.disabled and command.disabled_reason
            if reason and reason ~= "" then
                local prefix = if UNAVAILABLE.keepDetail and detail and detail ~= "" then detail .. " · " else ""
                detail = prefix .. UNAVAILABLE.prefix .. reason
            end""".replace("    ", "\t")
EDITED = DECLARED.replace("UNAVAILABLE.keepDetail and ", "").replace('UNAVAILABLE.prefix', '"Unavailable: "')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def replace(source, old, new):
    if source.count(old) != 1:
        raise ValueError(f"expected exactly one {old!r}")
    return source.replace(old, new)


def starters():
    base = (HERE / "base.luau").read_bytes()
    if digest(base) != BASE:
        raise ValueError("unexpected palette baseline")
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "base.luau"
        path.write_bytes(base)
        subprocess.run(
            ["patch", "-s", "-F", "0", "base.luau"],
            cwd=directory, input=(HERE / "actions.patch").read_bytes(), check=True,
        )
        common = path.read_bytes()
    if digest(common) != COMMON:
        raise ValueError("unexpected action adaptation")
    ordinary = common.decode()
    anchor = "local EXAMPLE:"
    declared = replace(ordinary, anchor, POLICY + "\n\n" + anchor)
    return {"ordinary": ordinary, "declarative": replace(declared, INLINE, DECLARED)}


def solution(arm, source):
    if arm == "ordinary":
        return replace(source, INLINE, EDITED)
    return replace(source, POLICY, 'local UNAVAILABLE = table.freeze({ prefix = "Unavailable: ", keepDetail = true })')


def diff(before, after):
    return "".join(difflib.unified_diff(before.splitlines(True), after.splitlines(True), "before", "after"))


def describe(before, after):
    return {
        "starter_bytes": len(before.encode()), "starter_sha256": digest(before.encode()),
        "submission_bytes": len(after.encode()), "submission_sha256": digest(after.encode()),
        "diff": diff(before, after),
    }


def run(before, after, rejection=None):
    with tempfile.TemporaryDirectory() as directory:
        first, second = (Path(directory) / name for name in ("before", "after"))
        first.write_text(before)
        second.write_text(after)
        result = subprocess.run([RUNNER, first, second], text=True, capture_output=True, timeout=15)
    if rejection:
        if result.returncode != 1 or rejection not in result.stderr:
            raise ValueError(f"expected rejection containing {rejection!r}, got {result}")
        return result.stderr.strip()
    if result.returncode:
        raise ValueError(result.stderr.strip())
    return json.loads(result.stdout)


def summarize(samples):
    summary = {}
    for stage in ("apply_ns", "undo_ns"):
        by_arm = {arm: [] for arm in ARMS}
        for pair in samples:
            for row in pair:
                by_arm[row["arm"]].extend(row[stage])
        deltas = [b - a for a, b in zip(*by_arm.values(), strict=True)]
        summary[stage] = {
            a: {"n": len(v), "median": statistics.median(v), "p95": sorted(v)[math.ceil(.95 * len(v)) - 1]}
            for a, v in by_arm.items()
        }
        summary[stage]["paired_median_delta"] = statistics.median(deltas)
    return summary


def controls(start):
    solutions = {a: solution(a, start[a]) for a in ARMS}
    arms = {}
    for arm, before in start.items():
        after = solutions[arm]
        leak = replace(
            after, "local reason = command.disabled and command.disabled_reason",
            "local reason = command.disabled_reason",
        )
        arms[arm] = {
            **describe(before, after),
            "unchanged": run(before, before, "expected rows"),
            "disabled_guard_removed": run(before, leak, "Ignore me"),
            "warmup": run(before, after),
        }
    pairs = []
    for i in range(16):
        pair = []
        for arm in ARMS if i % 2 == 0 else reversed(ARMS):
            rows = run(start[arm], solutions[arm])
            times = {k: [r.pop(k) for r in rows] for k in ("apply_ns", "undo_ns")}
            reference = [{k: v for k, v in r.items() if k not in times} for r in arms[arm]["warmup"]]
            if rows != reference:
                raise ValueError(f"inconsistent observations for {arm} at pair {i}")
            pair.append({"arm": arm, **times})
        pairs.append(pair)
    files = [HERE / name for name in ("trial.py", "task.md", "actions.patch", "parent.luau")]
    files += [ROOT / "app/components" / name for name in ("kbd.luau", "key-hints.luau")]
    files.append(ROOT / "crates/moonframe-docs/examples/palette_authoring.rs")
    return {
        "version": 1, "kind": "palette_mechanical_controls", "base_sha256": BASE,
        "common_sha256": COMMON, "runner_sha256": digest(RUNNER.read_bytes()),
        "files": {p.name: digest(p.read_bytes()) for p in files},
        "platform": platform.platform(), "arms": arms, "pairs": pairs, "summary": summarize(pairs),
    }


def strict(lsp, sources):
    """Use the repository checker offline, on the same captured bytes as the runtime."""
    config = ROOT / "app/.luaurc"
    definitions = ROOT / "types/moonframe.d.luau"
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / ".luaurc").write_bytes(config.read_bytes())
        (root / "parent.luau").write_bytes((HERE / "parent.luau").read_bytes())
        for name, source in sources.items():
            (root / f"{name}.luau").write_text(source)
        result = subprocess.run(
            [sys.executable, "-I", "scripts/luau-types.py", lsp.resolve(), root],
            cwd=ROOT, text=True, capture_output=True, timeout=30,
        )
    return {
        "lsp_sha256": digest(lsp.read_bytes()), "definitions_sha256": digest(definitions.read_bytes()),
        "config_sha256": digest(config.read_bytes()), "sources": [*sources, "parent"],
        "status": result.returncode, "diagnostics": (result.stdout + result.stderr).splitlines(),
    }


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("controls").add_argument("--lsp", type=Path)
    for name in ("prepare", "check"):
        command = commands.add_parser(name)
        command.add_argument("arm", choices=ARMS)
        command.add_argument("directory", type=Path)
        if name == "check":
            command.add_argument("--lsp", type=Path)
    args = parser.parse_args()
    start = starters()
    if args.command == "controls":
        report = controls(start)
        if args.lsp:
            sources = {f"{arm}-starter": before for arm, before in start.items()}
            sources.update({f"{arm}-edit": solution(arm, before) for arm, before in start.items()})
            report["strict"] = strict(args.lsp, sources)
        print(json.dumps(report, indent=2, ensure_ascii=False))
        if args.lsp and report["strict"]["status"]:
            raise SystemExit(1)
        return
    directory = args.directory
    before = start[args.arm]
    support = {"TASK.md": (HERE / "task.md").read_bytes(), "parent.luau": (HERE / "parent.luau").read_bytes()}
    if args.command == "prepare":
        directory.mkdir()
        for name, data in support.items():
            (directory / name).write_bytes(data)
        (directory / FILE).write_text(before)
        return
    report = {"version": 1, "kind": "palette_submission", "arm": args.arm, "human_review": None}
    try:
        if any((directory / name).read_bytes() != data for name, data in support.items()):
            raise ValueError("support file changed")
        after = (directory / FILE).read_bytes().decode()
        report.update(describe(before, after))
        report["explanation"] = (directory / "EXPLANATION.md").read_text()
        if not report["explanation"].strip():
            raise ValueError("missing explanation")
        if args.lsp:
            report["strict"] = strict(args.lsp, {"submission": after})
        report["observations"] = run(before, after)
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        report["error"] = str(error)
    print(json.dumps(report, indent=2, ensure_ascii=False))
    if "error" in report or report.get("strict", {}).get("status"):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
