"""Rebuild the CSV from observed controls and filtered app receipts without a VM."""
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
RUNS = [json.loads(line) for line in (RAW / "guest.jsonl").read_text().splitlines()]
CSV = RAW / "summary.csv"
CHECKS = RAW / "checksums.sha256"
STEPS = """start forward reverse focus activate space disable disabled-press disabled-space
disabled-return escape-forward reset skip-forward end skip-reverse again disabled-focus
refocused-space disabled-pointer enable recover recovered-tab recovered-focus recovered-space
recovered-press recovered-pointer""".split()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    sources = [p for p in HERE.iterdir() if p.suffix in {".rs", ".py", ".swift", ".patch"}]
    files = [*sources, *RAW.glob("*.log"), RAW / "guest.jsonl", CSV]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(files))


def trials(run):
    for event in run["events"]:
        if event["step"] == "trial":
            calls = [s for t, s in run["receipts"] if event["begin"] <= t < event["us"]]
            yield event, calls


def report():
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["arm", "step", "enabled", "focus", "callbacks", "status", "writable", "press"])
    for run in RUNS:
        for e, calls in trials(run):
            clicks = [s.removeprefix("click ") for s in calls if s.startswith("click ")]
            writer.writerow([run["arm"], e["id"], int(e["enabled"]), "+".join(e["focus"]),
                             "+".join(clicks), e.get("status", ""), int(e["writable"]), int(e["press"])])
    return out.getvalue()


class Policy(unittest.TestCase):
    def test_csv(self):
        self.assertEqual(CSV.read_bytes(), report().encode())
        self.assertEqual([r["arm"] for r in RUNS], ["semantic", "guarded", "native"])
        for r in RUNS:
            self.assertEqual([e["id"] for e, _ in trials(r)], STEPS)

    def test_guest(self):
        binaries = (RAW / "compile.log").read_text()
        for r in RUNS:
            self.assertEqual((r["status"], r["os"], r["alive"]), (0, "27.2", True))
            self.assertIn(r["probe"] + "  probe", binaries)
            if r["arm"] == "native":
                self.assertIn(r["binary"] + "  native", binaries)
            else:
                self.assertIn(r["binary"] + "  app", (RAW / "payload.log").read_text())
                self.assertIn("revised " + r["binary"], (RAW / "app.log").read_text())
            self.assertFalse(r["events"][0]["voiceOver"])
            self.assertFalse(r["events"][-1]["voiceOver"])
            self.assertEqual([e["status"] for e in r["events"] if e["step"] == "restore"], [0])
            self.assertEqual([e["withinAXFrame"] for e in r["events"] if e["step"] == "pointer"], [True, True])
        self.assertIn(digest(HERE/"native.swift"), (RAW / "payload.log").read_text())
        self.assertIn(digest(HERE/"main.rs"), (RAW / "app.log").read_text())
        self.assertIn("private-directory-removed", (RAW / "cleanup.log").read_text())

    def test_focus(self):
        for r in RUNS:
            native = r["arm"] == "native"
            semantic = r["arm"] == "semantic"
            focus = "Before"
            enabled = True
            for e, calls in trials(r):
                step = e["id"]
                old = focus
                if step in ("disable", "enable"):
                    enabled = step == "enable"
                if step in ("forward", "recovered-tab"):
                    focus = "After" if native else "Target"
                elif step in ("reverse", "reset", "again", "recover"):
                    focus = "Before"
                elif step in ("focus", "recovered-focus"):
                    focus = "Target"
                elif step == "disable" and native:
                    focus = "After"
                elif step == "escape-forward":
                    focus = "Before" if native else "After"
                elif step == "skip-forward":
                    focus = "Target" if semantic else "After"
                elif step == "end":
                    focus = "After"
                elif step == "skip-reverse":
                    focus = "Target" if semantic else "Before"
                elif step == "disabled-focus" and not native:
                    focus = "Target"
                self.assertEqual(e["focus"], [focus], (r["arm"], step))
                if not native:
                    observed = [s for s in calls if s.startswith("focus ")]
                    self.assertEqual(observed, ["focus "+focus] if old != focus else [], step)
                self.assertEqual(e["enabled"], enabled)
                self.assertEqual(e["press"], enabled or native or semantic)
                self.assertEqual((e["query"], e["writable"]), (0, enabled or not native))
                if e["kind"] in ("press", "focus"):
                    self.assertEqual(e["status"], 0)

    def test_activation(self):
        for r in RUNS:
            active = {"activate", "space", "recovered-space", "recovered-press", "recovered-pointer"}
            if r["arm"] == "semantic":
                active.update(["disabled-space", "disabled-return", "refocused-space", "disabled-pointer"])
            for e, calls in trials(r):
                clicks = [s for s in calls if s.startswith("click ")]
                self.assertEqual(clicks, ["click Target"] if e["id"] in active else [], e["id"])
            self.assertEqual(sum(s.startswith("click ") for _, s in r["receipts"]), len(active))
            self.assertEqual([s for _, s in r["receipts"] if s.startswith("enabled ")],
                             ["enabled false", "enabled true"])

    def test_headless(self):
        outcomes = [
            ("kit", 4, ["kit_key_interrupted", "kit_mouse_interrupted"]),
            ("kit-control", 4, ["kit_key_interrupted", "kit_mouse_interrupted"]),
            ("kit-fixed", 4, []),
            ("bound", 7, ["tests::keyboard_interrupted", "tests::pointer_interrupted"]),
            ("fixed", 7, []),
            ("old-life", 2, ["removing_click_listener_cancels_pending_key_press",
                             "removing_click_listener_cancels_pending_mouse_press"]),
            ("fixed-life", 2, []),
            ("clean-life", 2, []),
            ("old-drag", 1, []),
            ("fixed-drag", 1, []),
        ]
        for label, total, failures in outcomes:
            log = (RAW / (label + ".log")).read_text()
            should_pass = total - len(failures)
            self.assertEqual(re.findall(r"^    ([a-z_:]+)$", log, re.M), failures, label)
            self.assertIn(f"{should_pass} passed; {len(failures)} failed; 0 ignored", log)
            if failures and "life" not in label:
                self.assertEqual(log.count('["Target"])'), len(failures), label)

    def test_patch(self):
        diff = HERE / "gpui.patch"
        stage = (RAW / "stage.log").read_text()
        self.assertIn(digest(diff), stage)
        self.assertIn(digest(HERE / "lifecycle.rs"), stage)
        for line in (RAW / "clean-stage.log").read_text().splitlines():
            if line.startswith("src/"):
                self.assertIn("gpui " + line, stage)
        for label in ("kit-control-link", "kit-fixed-link", "kit-link2"):
            self.assertIn(digest(HERE / "kit.rs"), (RAW / (label + ".log")).read_text())
        for link, labels in (("bound-link", ["kit-control-link", "old-life-link", "old-drag-link"]),
                             ("fixed-link", ["kit-fixed-link", "fixed-life-link", "fixed-drag-link"])):
            builds = (RAW / (link + ".log")).read_text()
            self.assertIn(digest(HERE / "tests.rs"), builds)
            for label in labels:
                self.assertIn(builds.splitlines()[0], (RAW / (label + ".log")).read_text())
        for label in ("patch-compile", "clean-compile"):
            lib = (RAW / (label + ".log")).read_text().splitlines()[-1]
            name = "fixed-life-link" if label == "patch-compile" else "clean-life-link"
            self.assertIn(lib, (RAW / (name + ".log")).read_text())

    def test_hashes(self):
        self.assertEqual(CHECKS.read_text(), manifest())


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        CSV.write_bytes(report().encode())
        CHECKS.write_text(manifest())
    else:
        unittest.main()
