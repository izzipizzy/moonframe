#!/usr/bin/env python3
"""Live macOS Accessibility focus, IME dead-key, and post-review focus check.

Runs a disposable Luau app on both GPUI and Rune release binaries on a physical
Mac and verifies:
  1. Single-line search exposes AXTextField and reports AXTextField on both
     AXSystemWide and AXApplication kAXFocusedUIElementAttribute.
  2. Keyboard input ('b') and macOS dead-key IME composition (Option+E, E -> 'é')
     deliver cleanly.
  3. Multiline draft exposes AXTextArea and reports AXTextArea on both
     AXSystemWide and AXApplication kAXFocusedUIElementAttribute.
  4. Clicking Reject, Approve (+ live component file reload), and Undo (+ live
     component file reload) keeps focus on AXTextArea so typing 'd', 'g', 'b'
     immediately reaches the draft ('bcdgb') on BOTH GPUI and Rune.
"""

import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent

COMP_BEFORE = """return component {
    build = function(props)
        local p = props or {}
        return ui.row {
            ui.text { p.title or "" },
            ui.text { p.detail or "" },
        }
    end,
}
"""

MAIN_LUAU = """local row = use "message-line"
return mod {
    init = function(saved)
        return saved or { search = "", draft = "", stage = "idle" }
    end,
    update = function(state, msg)
        if type(msg) == "table" and msg.msg == "search" then
            state.search = msg.value
        elseif type(msg) == "table" and msg.msg == "draft" then
            state.draft = msg.value
        elseif msg == "reject" then
            state.stage = "rejected"
        elseif msg == "approve" then
            state.stage = "applied"
        elseif msg == "undo" then
            state.stage = "undone"
        end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            gap = "normal",
            row { title = "Friday release", detail = "9:42" },
            ui.text { "stage:" .. state.stage .. " search:" .. state.search .. " draft:" .. state.draft },
            ui.input {
                id = "search",
                value = state.search,
                change = "search",
                placeholder = "Search people or messages…",
            },
            ui.row {
                gap = "small",
                ui.button { "Reject", msg = "reject" },
                ui.button { "Approve", msg = "approve" },
                ui.button { "Undo", msg = "undo" },
            },
            ui.input {
                id = "draft",
                multiline = true,
                rows = 4,
                value = state.draft,
                change = "draft",
                placeholder = "Write a reply",
            },
        }
    end,
}
"""


def stage_app(root: Path) -> Path:
    app_dir = root / "app"
    (app_dir / "components").mkdir(parents=True, exist_ok=True)
    (app_dir / "main.luau").write_text(MAIN_LUAU)
    shutil.copy2(REPO / "app" / "style.luau", app_dir / "style.luau")
    comp = app_dir / "components" / "message-line.luau"
    comp.write_text(COMP_BEFORE)
    return app_dir


def run_one(name: str, binary: Path, probe_bin: Path, out_dir: Path) -> dict:
    run_dir = out_dir / name
    run_dir.mkdir(parents=True, exist_ok=True)
    app_dir = stage_app(run_dir)
    user_dir = run_dir / "user"
    user_dir.mkdir(exist_ok=True)
    comp_path = app_dir / "components" / "message-line.luau"

    if name == "rune":
        cmd = [str(binary), "--no-user"]
    else:
        cmd = [str(binary), "--user", str(user_dir), "--no-user", "--release", str(app_dir)]
    log_path = run_dir / "app.log"
    with open(log_path, "w") as log:
        proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT, cwd=run_dir)
        try:
            time.sleep(1.5)
            if proc.poll() is not None:
                raise RuntimeError(f"{name} exited early ({proc.returncode}): {log_path.read_text()}")
            res = subprocess.run(
                [str(probe_bin), str(proc.pid), str(comp_path)],
                capture_output=True,
                text=True,
                timeout=45,
            )
        finally:
            if proc.poll() is None:
                proc.send_signal(signal.SIGTERM)
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()

    rows = json.loads(res.stdout) if res.stdout.strip() else []
    (run_dir / "probe.json").write_text(json.dumps(rows, indent=2) + "\n")
    return {
        "backend": name,
        "probe_exit": res.returncode,
        "stderr": res.stderr.strip(),
        "rows": rows,
    }


def summarize(result: dict) -> dict:
    by_step = {row["step"]: row for row in result["rows"]}

    def focus(step: str) -> dict:
        r = by_step.get(step, {})
        return {
            "system": r.get("system"),
            "app": r.get("app"),
            "systemFocused": r.get("systemFocused"),
            "appFocused": r.get("appFocused"),
            "appValue": r.get("appValue"),
        }

    def text_with(step: str, prefix: str):
        for t in by_step.get(step, {}).get("texts", []):
            if t.startswith(prefix):
                return t
        return None

    def field(step: str, role: str):
        for f in by_step.get(step, {}).get("fields", []):
            if f.get("role") == role:
                return f
        return None

    return {
        "backend": result["backend"],
        "probe_exit": result["probe_exit"],
        "search_clicked_focus": focus("search-clicked-focus"),
        "search_typed_focus": focus("search-typed-focus"),
        "search_typed_field": field("search-typed-scan", "AXTextField"),
        "search_deadkey_committed_focus": focus("search-deadkey-committed-focus"),
        "search_deadkey_committed_field": field("search-deadkey-committed-scan", "AXTextField"),
        "draft_clicked_focus": focus("draft-clicked-focus"),
        "draft_bc_field": field("draft-bc-scan", "AXTextArea"),
        "after_reject_focus": focus("after-reject-focus"),
        "after_reject_typed_field": field("after-reject-typed-scan", "AXTextArea"),
        "after_approve_reload_focus": focus("after-approve-reload-focus"),
        "after_approve_typed_field": field("after-approve-typed-scan", "AXTextArea"),
        "after_approve_stacked": any(
            "(stacked)" in t for t in by_step.get("after-approve-typed-scan", {}).get("texts", [])
        ),
        "after_undo_reload_focus": focus("after-undo-reload-focus"),
        "after_undo_typed_field": field("after-undo-typed-scan", "AXTextArea"),
        "after_undo_restored": not any(
            "(stacked)" in t for t in by_step.get("after-undo-typed-scan", {}).get("texts", [])
        ),
        "final_stage_text": text_with("after-undo-typed-scan", "stage:"),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gpui", required=True, help="Path to GPUI moonframe binary")
    parser.add_argument("--rune", required=True, help="Path to Rune moonframe binary")
    parser.add_argument("--out", help="Output directory (default: mktemp)")
    args = parser.parse_args()

    out_dir = Path(args.out).resolve() if args.out else Path(tempfile.mkdtemp(prefix="mf-ax-check-"))
    out_dir.mkdir(parents=True, exist_ok=True)
    probe_bin = out_dir / "ax_focus_probe"
    subprocess.run(
        ["swiftc", "-O", str(HERE / "ax_focus_probe.swift"), "-o", str(probe_bin)],
        check=True,
    )

    awake = subprocess.Popen(["caffeinate", "-d", "-u", "-t", "120"])
    time.sleep(0.6)
    try:
        summaries = {}
        for name, bin_path in [("gpui", Path(args.gpui)), ("rune", Path(args.rune))]:
            res = run_one(name, bin_path, probe_bin, out_dir)
            summaries[name] = summarize(res)
    finally:
        awake.terminate()

    report = {"out": str(out_dir), "results": summaries}
    (out_dir / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
