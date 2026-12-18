"""Offline validation of real VM observations. No input or VM access."""
import hashlib
import json
from pathlib import Path
import unittest

from results import analyze, read

ROOT = Path(__file__).resolve().parent.parent
RAW = ROOT / "raw/native-voice"


def traces(name):
    return list(read(RAW / (name + ".log")))


def final(name):
    records = traces(name)
    if [r["engine"] for r in records] != ["gpui", "rune"]:
        raise ValueError("missing or repeated engine")
    return records


def summary():
    return [analyze(r) for name in ("ax3", "vo3") for r in final(name)]


def steps(r):
    return {e["step"]: e for e in r["events"]}


class NativeVoice(unittest.TestCase):
    def test_evidence(self):
        for line in (RAW / "evidence.sha256").read_text().splitlines():
            digest, name = line.split("  ", 1)
            self.assertEqual(hashlib.sha256((ROOT / name).read_bytes()).hexdigest(), digest, name)
        self.assertEqual(json.loads((RAW / "summary.json").read_text()), summary())
        for name, stage, compiled in [("ax3", "ready-stage", "ready-verify"), ("vo3", "keys-stage", "keys-verify")]:
            manifest = (RAW / (stage + ".log")).read_text()
            verification = (RAW / (compiled + ".log")).read_text()
            for r in final(name):
                self.assertIn(r["binary"] + "  " + r["engine"] + "-parallel", manifest)
                self.assertIn(r["fixture"] + "  app/main.luau", manifest)
                self.assertIn(r["probe"] + "  probe", verification)
                self.assertIn("main.swift: OK", verification)
                self.assertIn("app/main.luau: OK", verification)

    def test_retained_pilots(self):
        self.assertEqual(steps(traces("ax")[1])["failure"]["reason"], "badOwner")
        self.assertEqual(traces("vo")[0]["code"], 4)
        reset = (RAW / "welcome-reset.log").read_text().splitlines()
        self.assertIn("com.apple.VoiceOverQuickstart", reset)
        self.assertTrue(json.loads(reset[0])[0]["vo"])
        self.assertFalse(json.loads(reset[-1])[0]["vo"])
        for r in final("vo2"):
            self.assertTrue(steps(r)["active"]["voRunning"])
            self.assertFalse(r["receipts"])
        self.assertEqual([r["code"] for r in traces("ax2")], [0, 0])

    def test_geometry_and_restoration(self):
        for r in final("ax3") + final("vo3"):
            s, e = analyze(r), steps(r)
            self.assertTrue(r["alive"])
            self.assertEqual(r["code"], 0)
            self.assertEqual(s["vo"], [False, False])
            self.assertEqual(e["restore-pointer"]["status"], 0)
            self.assertEqual(s["scan"]["Target"][2:], [48, 32])
            self.assertEqual(s["hit"]["feed-hit"], "Third")
            self.assertEqual(e["feed-hit"]["status"], 0)
            x, y = e["feed-hit"]["point"]
            left, top, width, height = s["scan"]["First"]
            self.assertTrue(left <= x < left + width and top <= y < top + height)
            self.assertEqual(s["scrolled"], s.get("after-stationary", s.get("after-press")))
            if r["engine"] == "gpui":
                self.assertEqual(s["scrolled"]["First"][3], 0)
                self.assertEqual(s["scrolled"]["Second"][3], 0)
            else:
                self.assertNotIn("First", s["scrolled"])
                _, second_y, _, second_height = s["scrolled"]["Second"]
                self.assertLessEqual(second_y + second_height, top)
            # Reject ambiguous delayed attribution to a later input.
            for t, label in r["receipts"]:
                previous = [event for event in r["events"] if event.get("begin", t+1) <= t]
                self.assertTrue(previous)
                self.assertLess(t - previous[-1]["begin"], 500_000, label)
        state = json.loads((RAW / "end-state.log").read_text().splitlines()[0])[0]
        self.assertFalse(state["vo"] or state["voRunning"])

    def test_ax(self):
        for r in final("ax3"):
            rune = r["engine"] == "rune"
            s = analyze(r)
            self.assertEqual(s["hit"], {"partial-hit":"Second", "outside-hit":"-", "feed-hit":"Third",
                                        "above-hit":"Target", "post-hit":"Third"})
            expected = {"target-press":["Target"], "target-pointer":["Target"], "neighbor-pointer":["Neighbor"],
                        "partial-press":["Second"], "retained-press":["First"] if rune else [],
                        "second-hidden-press":["Second"] if rune else [], "last-pointer":["Target"]}
            if not rune:
                expected["fresh-press"] = []
            self.assertEqual(s["receipt"], expected)
            for step, e in steps(r).items():
                if step.endswith("-press") and "button" in e:
                    self.assertEqual(e["status"], 0)
            second = next(b for b in steps(r)["scrolled"]["buttons"] if b["name"] == "Second")
            self.assertTrue(second["press"] and second["enabled"])

    def test_voiceover(self):
        for r in final("vo3"):
            e, s = steps(r), analyze(r)
            rune = r["engine"] == "rune"
            self.assertFalse(e["off-state"]["vo"] or e["off-state"]["voRunning"])
            for step in ("active", "target-state", "neighbor-state", "first-state", "routed-state"):
                self.assertTrue(e[step]["vo"] and e[step]["voRunning"] and e[step]["front"])
            self.assertEqual(e["stationary-space"]["key"], 49)
            self.assertTrue(e["stationary-space"]["vo"])
            self.assertLess(e["wheel"]["us"], e["stationary-space"]["begin"])
            self.assertLess(e["stationary-space"]["us"], e["routed-route"]["begin"])
            actual = {k:v for k,v in s["receipt"].items() if v}
            expected = {"target-space":["Target"], "neighbor-space":["Neighbor"], "first-space":["First"],
                        "routed-space":["Third"], "next-1":["Fourth"]}
            if rune:
                expected["stationary-space"] = ["First"]
            else:
                expected.update({"next-2":["Fourth"], "next-3":["Fourth"]})
            self.assertEqual(actual, expected)


if __name__ == "__main__":
    unittest.main(verbosity=2)
