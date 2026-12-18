"""Recover the Luau receipts from AX observations, including the returning key."""
import csv
import io
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
ARMS = ("stock", "revised")
COLUMNS = "arm case input step revision enabled count last focus bound click same".split()
BASE = ("redraw", "replace", "interrupt")
CASES = [("pointer", name) for name in BASE] + [
    ("keyboard", name) for name in (*BASE, "repeat", "repeat_gap", "repeat_only", "cross", "cross_gap")
]


def guests():
    return [json.loads(line) for line in (RAW / "guest.jsonl").read_text().splitlines()]


def table():
    buf = io.StringIO()
    out = csv.writer(buf, lineterminator="\n")
    out.writerow(COLUMNS)
    for run in guests():
        for event in run["events"]:
            if "case" in event:
                row = [run["arm"], *(event[col] for col in COLUMNS[1:])]
                out.writerow([int(v) if isinstance(v, bool) else v for v in row])
    return buf.getvalue().encode()


def verify(test, run):
    events = run["events"]
    test.assertEqual((run["status"], run["alive"], run["stderr_bytes"]), (0, True, 0))
    test.assertEqual([events[i]["step"] for i in (0, -2, -1)], ["start", "restore", "end"])
    test.assertEqual([events[i]["voiceOver"] for i in (0, -1)], [False, False])
    test.assertEqual(events[-2]["status"], 0)
    test.assertTrue(events[-2]["same"] and events[-2]["keyboardSame"])
    test.assertTrue(all(a["us"] <= b["us"] for a, b in zip(events, events[1:])))
    test.assertEqual([(e["trial"], e["flag"]) for e in events if e["step"] == "postRepeat"],
                     [("repeat", 1), ("repeat_gap", 1), ("repeat_only", 1)])
    test.assertEqual([(e["trial"], e["code"]) for e in events if e["step"] == "postReturnUp"],
                     [("cross", 36), ("cross_gap", 36)])
    states = [e for e in events if "case" in e]
    test.assertEqual(len({tuple(e["bounds"]) for e in states}), 1)
    count, last, index = 0, "none", 0
    for trial, (kind, name) in enumerate(CASES):
        cross = name in ("cross", "cross_gap")
        gap = name in ("interrupt", "repeat_gap", "cross_gap")
        cancel = run["arm"] == "revised" and (gap or name == "repeat_only")
        steps = ["reset", "seed", "down", "middle", "ready"]
        if name in ("repeat", "repeat_gap"):
            steps.append("held")
        if cross:
            steps.append("return_up")
        steps.extend(["up", "fresh", "again"])
        for step in steps:
            row = states[index]
            index += 1
            test.assertEqual((row["input"], row["case"], row["step"]), (kind, name, step))
            test.assertTrue(row["same"])
            test.assertEqual(row["bounds"][2:], [180, 44])
            offset = min(steps.index(step) - 2, 2)
            test.assertEqual(row["revision"], trial * 3 + 1 + max(0, offset))
            if step != "reset":
                test.assertEqual(row["focus"], kind == "keyboard")
            enabled = not (step == "middle" and gap)
            test.assertEqual((row["enabled"], row["click"]), (enabled, enabled))
            changed = gap or cross or name == "replace"
            bound = "new" if changed and offset == 2 else "old"
            test.assertEqual(row["bound"], bound)
            release = "return_up" if cross else "up"
            if step in ("fresh", "again") or (step == release and not cancel):
                count += 1
                last = bound
            test.assertEqual((row["count"], row["last"]), (count, last), (run["arm"], kind, name, step))
    test.assertEqual(index, len(states))
