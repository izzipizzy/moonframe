"""Verify the recorded GPUI dispatch and macOS delivery without Cargo, a VM or a display."""
from pathlib import Path
import hashlib
import json
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
ARMS = ("custom", "revised")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def log(name):
    return (RAW / f"{name}.log").read_text()


def records():
    return [json.loads(line) for line in (RAW / "guest.jsonl").read_text().splitlines()]


def delivered(record):
    # Same guest clock. Attribute only ordered callbacks before the next request.
    actions = [item for item in record["events"] if "begin" in item]
    end = record["events"][-1]["us"]
    stops = [item["begin"] for item in actions[1:]] + [end]
    result = {}
    for item, stop in zip(actions, stops):
        result[item["step"]] = [label for ts, label in record["receipts"] if item["begin"] <= ts < stop]
    return result


def matrix(arm):
    rows = re.findall(r"^test ([\w:]+) \.\.\. (ok|FAILED)$", log(arm), re.M)
    return dict(rows)


def summary():
    result = {}
    for record in records():
        arm = record["arm"]
        tests = matrix(arm)
        result[arm] = {
            "passed": list(tests.values()).count("ok"),
            "failed": [name for name, status in tests.items() if status == "FAILED"],
            "capture_retained": "1 passed; 0 failed" in log("pointer-" + arm),
            "receipts": delivered(record),
        }
    return result


def manifest():
    files = [*RAW.glob("*.log"), RAW/"guest.jsonl", RAW/"summary.json", *HERE.glob("*.py"),
             *HERE.glob("*.rs"), *HERE.glob("*.swift"), HERE/"gpui.patch"]
    return "".join(f"{sha(p.read_bytes())}  {p.relative_to(HERE.parent)}\n" for p in sorted(files))


class Delivery(unittest.TestCase):
    def test_matrix(self):
        self.assertEqual(set(matrix("custom")), set(matrix("revised")))
        self.assertEqual(len(matrix("revised")), 25)
        self.assertTrue(all(status == "ok" for status in matrix("revised").values()))
        self.assertEqual(summary()["custom"]["failed"], [
            "overlap::tests::blocked_center_cannot_redirect",
            "overlap::tests::nested_click_is_targeted",
            "overlap::tests::shared_hit_does_not_activate_sibling",
        ])
        self.assertIn('left: ["Front"]', log("custom"))
        self.assertIn('left: ["Glass"]', log("custom"))
        self.assertIn('left: (["Child", "Parent"], ["Child", "Parent"])', log("custom"))

    def test_pointer_capture(self):
        self.assertIn('left: (false, ["down", "click", "up"], ["down", "click", "up"])',
                      log("pointer-custom"))
        self.assertIn('left: (true, ["click"], ["down", "click", "up"])',
                      log("pointer-revised-pilot"))
        self.assertIn('1 passed; 0 failed', log("pointer-revised"))

    def test_guest(self):
        self.assertEqual([r["arm"] for r in records()], list(ARMS))
        for record in records():
            self.assertTrue(record["alive"])
            self.assertEqual((record["status"],record["stderr_bytes"]), (0,0))
            events = record["events"]
            self.assertEqual([e["voiceOver"] for e in events if "voiceOver" in e],[False,False])
            self.assertEqual([e["status"] for e in events if e["step"]=="restore"], [0])
            buttons = next(e["buttons"] for e in events if e.get("buttons"))
            self.assertEqual(len(buttons),8)
            self.assertTrue(all(b["enabled"] and b["press"] for b in buttons))
            bounds = {b["name"]:b["bounds"] for b in buttons}
            for under,over in [("Back","Front"),("Custom","Shield"),("Shared","Glass"),("Parent","Child")]:
                x,y,w,h = bounds[under]
                self.assertEqual((w,h),(240,44))
                self.assertEqual(bounds[over],[x+80,y,80,h])
            self.assertEqual([e["status"] for e in events if e["step"].startswith("ax-")], [0]*8)
            self.assertEqual([e["hitRole"] for e in events if "hitRole" in e],["AXWindow"]*2)
            expected = {"ax-Back":[], "ax-Front":["Front"], "ax-Custom":["Explicit"],
                        "ax-Shared":["Shared"], "ax-Parent":["Parent"], "ax-Child":["Child"],
                        "ax-Glass":["Glass"], "ax-Shield":["Shield"],
                        "pointer-Front":["Front"], "pointer-Back":["Back"]}
            if record["arm"]=="custom":
                expected.update({"ax-Back":["Front"],"ax-Shared":["Glass"],
                                 "ax-Parent":["Child","Parent"],"ax-Child":["Child","Parent"]})
            self.assertEqual(delivered(record),expected)
            self.assertEqual([v for group in expected.values() for v in group],
                             [v for _,v in record["receipts"]])
        self.assertIn("private-directory-removed",log("cleanup"))

    def test_provenance(self):
        for record in records():
            arm=record["arm"]
            binary = log("app-"+arm+"2")
            self.assertIn(record["binary"],binary)
            self.assertIn(record["binary"],log("payload"))
            self.assertIn(record["probe"],log("guest-build"))
            self.assertIn(sha((HERE/"app.rs").read_bytes()),binary)
            self.assertIn(log("tests-"+arm).splitlines()[0],binary)
            self.assertIn(log("link-pointer-"+arm+"2").splitlines()[0],binary)
        self.assertEqual(log("tests-custom").splitlines()[1], log("tests-revised").splitlines()[1])
        self.assertEqual(log("link-pointer-custom2").splitlines()[1], log("link-pointer-revised2").splitlines()[1])
        self.assertIn(log("tests-revised").splitlines()[0],log("compile2"))

    def test_patch(self):
        data=(HERE/"gpui.patch").read_bytes()
        self.assertIn(sha(data),log("apply"))
        self.assertNotIn(b"probe_action(",data)
        self.assertNotIn(b"LISTENER_ARM",data)
        for name in ("overlap.rs","pointer.rs"):
            self.assertIn(sha((HERE/name).read_bytes()),log("apply"))
        for line in log("stage2").splitlines():
            if line.startswith("src/"):
                self.assertIn(line,log("apply"))
        for line in log("package").splitlines():
            self.assertIn(line,log("apply"))

    def test_integrity(self):
        self.assertEqual(json.loads((RAW/"summary.json").read_text()),summary())
        self.assertEqual((RAW/"checksums.sha256").read_text(),manifest())
        for path in RAW.glob("*.log"):
            self.assertNotRegex(path.read_text(),r"/Users/|/tmp/|/private/|/var/folders/|\x1b")


if __name__ == "__main__":
    if sys.argv[1:]==["--record"]:
        (RAW/"summary.json").write_text(json.dumps(summary(),indent=2)+"\n")
        (RAW/"checksums.sha256").write_text(manifest())
    else:
        unittest.main()
