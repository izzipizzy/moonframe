"""Offline delivery checks for the fixed GPUI focus fixture."""
import hashlib
import json
from pathlib import Path
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
SUM = RAW / "summary.json"
CHECKS = RAW / "checksums.sha256"
RUNS = [json.loads(s) for s in (RAW / "guest.jsonl").read_text().splitlines()]
ARMS = ["custom", "revised"]
EXPECTED = {
    "ax-Plain": ("Draft", ["Plain"]),
    "ax-Explicit": ("Draft", ["Explicit"]),
    "ax-OptIn": ("OptIn", ["OptIn"]),
    "ax-Keep": ("Draft", ["Keep"]),
    "ax-Parent": ("Draft", ["Parent"]),
    "ax-Child": ("Draft", ["Child"]),
    "ax-Back": ("Draft", []),
    "ax-Disabled": ("Draft", []),
    "focus-Plain": ("Plain", []),
    "focus-Disabled": ("Disabled", []),
    "focus-Draft": ("Draft", []),
    "pointer-Plain": ("Plain", ["Plain"]),
    "pointer-Keep": ("Draft", ["Keep"]),
    "pointer-Back": ("Front", ["Front"]),
}
PREVIOUS = {
    "ax-Plain": ("Plain", ["Plain"]),
    "ax-Parent": ("Child", ["Child", "Parent"]),
    "ax-Child": ("Child", ["Child", "Parent"]),
    "ax-Back": ("Front", ["Front"]),
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    paths = [p for p in HERE.iterdir() if p.suffix in {".rs", ".py", ".swift"}]
    paths += [*RAW.glob("*.log"), RAW / "guest.jsonl", SUM]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(paths))


def steps(run, name):
    return [e for e in run["events"] if e["step"] == name]


def receipts(run, start, end):
    return [s.split() for t, s in run["receipts"] if start <= t < end]


def summarize(run, e):
    clicks = [s[1] for s in receipts(run, e["begin"], e["key"]) if s[0] in ("click", "listener")]
    n = e["after"]["length"]
    m = e["typed"]["length"]
    return dict(before=e["before"]["flags"][0], after=e["after"]["flags"][0],
                clicks=clicks, accepted=m == n + 1, from_length=n, to_length=m,
                status=e.get("status"))


def summary():
    data = {r["arm"]: {e["id"]: summarize(r, e) for e in steps(r, "trial")} for r in RUNS}
    return json.dumps(data, indent=2) + "\n"


class Delivery(unittest.TestCase):
    def test_summary_and_hashes(self):
        self.assertEqual([r["arm"] for r in RUNS], ARMS)
        self.assertEqual(SUM.read_text(), summary())
        self.assertEqual(CHECKS.read_text(), manifest())

    def test_builds(self):
        libs = set()
        for r in RUNS:
            arm = r["arm"]
            def build(suffix):
                return dict(line.split() for line in (RAW / f"{arm}-{suffix}.log").read_text().splitlines())
            app = build("app")
            self.assertEqual(app.pop(arm), r["binary"])
            for suffix in ("tests", "link14"):
                tests = build(suffix)
                tests.pop(arm + "-tests")
                self.assertEqual(tests, app)
            libs.add(app["libgpui-625b8de02edcc69c.rlib"])
            for source in ("main.rs", "field.rs"):
                self.assertEqual(app[source], digest(HERE / source))
            self.assertIn(r["binary"] + "  " + arm, (RAW / "payload2.log").read_text())
            self.assertIn(r["probe"] + "  probe", (RAW / "guest-build2.log").read_text())
        self.assertEqual(len(libs), 2)

    def test_headless(self):
        for arm in ARMS:
            failed = ["blocked", "child", "parent", "plain"] if arm == "custom" else []
            for suffix, count in (("", 13), ("-14", 14)):
                log = (RAW / f"{arm}{suffix}.log").read_text()
                self.assertEqual(re.findall(r"^    tests::(\w+)$", log, re.M), failed)
                self.assertIn(f"{count-len(failed)} passed; {len(failed)} failed; 0 ignored", log)
                self.assertEqual(len(set(re.findall(r"^test tests::(\w+)", log, re.M))), count)
            for name in ("disabled-focus", "disabled-focused-click"):
                self.assertIn(name + ': before=("Disabled", "seedd") receipts=[] after=("Disabled", "seedd")', log)

    def test_guest(self):
        pilot = json.loads((RAW / "guest.log").read_text().splitlines()[0])
        self.assertEqual((pilot["status"], pilot["events"], pilot["receipts"]), (2, [], []))
        for r in RUNS:
            self.assertEqual((r["os"], r["status"], r["alive"]), ("27.2", 0, True))
            self.assertEqual(steps(r, "start")[0]["keyboard"], "com.apple.keylayout.French")
            for k in ("start", "end"):
                self.assertFalse(steps(r, k)[0]["voiceOver"])
            self.assertEqual(steps(r, "restore")[0]["status"], 0)
            buttons = steps(r, "tree")[-1]["buttons"]
            self.assertEqual(len(buttons), 10)
            for b in buttons:
                self.assertEqual(b["press"], b["name"] != "Draft")
                self.assertEqual(b["enabled"], b["name"] != "Disabled")
            self.assertEqual([e["id"] for e in steps(r, "trial")], list(EXPECTED))
            for e in steps(r, "reset") + steps(r, "pointer"):
                self.assertTrue(e["withinAXFrame"])

    def test_focus_and_keys(self):
        for r in RUNS:
            expected = EXPECTED | (PREVIOUS if r["arm"] == "custom" else {})
            length = 5
            self.assert_state(steps(r, "initial")[0], "Draft", length)
            for e in steps(r, "trial"):
                name = e["id"]
                focus, clicks = expected[name]
                before = "Plain" if name == "focus-Draft" else "Draft"
                self.assert_state(e["before"], before, length)
                self.assert_state(e["after"], focus, length)
                if name.startswith("focus-"):
                    self.assertEqual((e["writableQuery"], e["writable"]), (0, True))
                if not name.startswith("pointer-"):
                    self.assertEqual(e["status"], 0)
                calls = receipts(r, e["begin"], e["key"])
                kind = "listener" if name == "ax-Explicit" else "click"
                draft = "seed" + "d" * (length-4)
                actions = [[kind, c, focus, draft] for c in clicks]
                if focus != before:
                    actions.append(["focus", focus, focus, draft])
                # Pointer-down can notify focus before up. Verify receiver order independently.
                self.assertCountEqual(calls, actions, name)
                self.assertEqual(summarize(r, e)["clicks"], clicks, name)
                edits = receipts(r, e["key"], e["us"])
                length += int(focus == "Draft")
                self.assertEqual(edits, [["edit", "Draft", "Draft", draft+"d"]] if focus == "Draft" else [])
                self.assert_state(e["typed"], focus, length)
            self.assert_state(steps(r, "recovered")[0], "Draft", length + 1)
            self.assertEqual([s.split()[-1] for _, s in r["receipts"] if s.startswith("edit ")],
                             ["seed" + "d"*i for i in range(1, length-2)])

    def assert_state(self, state, focus, length):
        self.assertEqual((state["flags"], state["length"]), ([focus], length))
        self.assertEqual((state["query"], state["role"], state["focus"]), (0, "AXWindow", "unmatched"))


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        SUM.write_text(summary())
        CHECKS.write_text(manifest())
    else:
        unittest.main()
