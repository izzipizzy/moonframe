"""Offline checks over the macOS guest observations. No app or VM access."""
import hashlib
import json
from pathlib import Path
import unittest

from results import analyze, read

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/visible-press"


def records():
    for mode in ("ax", "vo"):
        for arm in ("before","after"):
            for record in read(RAW / f"{mode}-{arm}.log"):
                if record["code"] == 0:
                    yield record
    yield from read(RAW / "vo-wait.log")


def summary():
    return [analyze(r) for r in records()]


class Activation(unittest.TestCase):
    def test_evidence(self):
        for line in (RAW / "evidence.sha256").read_text().splitlines():
            digest, name = line.split("  ", 1)
            self.assertEqual(hashlib.sha256((HERE.parent / name).read_bytes()).hexdigest(), digest, name)
        self.assertEqual(json.loads((RAW/"summary.json").read_text()), summary())
        self.assertIn("3 passed; 0 failed", (RAW/"unit-after.log").read_text())
        self.assertIn("0 passed; 3 failed", (RAW/"unit-before.log").read_text())

    def test_complete_pairs(self):
        seen = set()
        manifest = (RAW / "payload.log").read_text()
        for r in records():
            key = r["mode"], r["policy"], r["engine"]
            self.assertNotIn(key, seen)
            seen.add(key)
            self.assertEqual(r["code"], 0)
            self.assertTrue(r["alive"])
            self.assertIn(r["binary"] + "  " + r["engine"] + "-parallel", manifest)
            self.assertIn(r["fixture"] + "  app/main.luau", manifest)
            self.assertFalse(r["initial"]["vo"] or r["final"]["vo"])
            steps = {e["step"]:e for e in r["events"]}
            self.assertEqual(steps["restore-pointer"]["status"], 0)
            for t, _ in r["receipts"]:
                last = max(e["begin"] for e in r["events"] if e.get("begin",t+1) <= t)
                self.assertLess(t-last, 350_000)
        self.assertEqual(seen, {(m,p,h) for m in ("ax","vo") for p in ("before","after") for h in ("gpui","rune")})

    def test_voiceover(self):
        for r in records():
            if r["mode"] != "vo":
                continue
            s = analyze(r)
            e = {event["step"]:event for event in r["events"]}
            for name in ("active","target-state","first-state","routed-state"):
                self.assertTrue(e[name]["voRunning"] and e[name]["vo"] and e[name]["front"])
            receipts = s["receipt"]
            for step, label in (("target","Target"),("neighbor","Neighbor"),("first","First"),("routed","Third")):
                self.assertEqual(receipts[step+"-space"], [label])
            self.assertFalse(receipts["off-space"])
            self.assertEqual(s["hit"]["feed-hit"], "Third")
            rune = r["engine"] == "rune"
            self.assertEqual(receipts["stationary-space"], ["First"] if rune and r["policy"] == "before" else [])
            self.assertEqual(s["hit"]["after-hit"],"First" if rune and r["policy"] == "after" else "Third")
            self.assertEqual(receipts["confirm-space"], ["First"] if rune else [])

    def test_reenabled(self):
        r, = read(RAW/"fresh.log")
        s = analyze(r)
        self.assertEqual(r["code"],0)
        self.assertEqual(r["engine"],"rune")
        self.assertEqual(s["hit"]["enabled-hit"],"First")
        self.assertEqual(s["receipt"]["fresh-enabled"],["First"])
        self.assertEqual(s["receipt"]["fresh-pointer"],["First"])
        self.assertFalse(s["same"]["enabled-id"])
        self.assertEqual(s["vo"],[False,False])

    def test_qualified_controls(self):
        combined = list(read(RAW/"vo-after.log"))
        self.assertTrue(any(r["code"] == 4 for r in combined))
        failed, = read(RAW/"vo-retry.log")
        self.assertFalse(analyze(failed)["receipt"]["target-space"])
        for log in ("welcome-reset","reset2"):
            states = [json.loads(line)[0] for line in (RAW/(log+".log")).read_text().splitlines() if line.startswith("[{")]
            self.assertFalse(states[-1]["vo"])
        final = json.loads((RAW/"end-state.log").read_text().splitlines()[0])[0]
        self.assertFalse(final["vo"] or final["voRunning"] or final["voFront"])

    def test_ax(self):
        for r in records():
            if r["mode"] != "ax":
                continue
            s = analyze(r)
            got = s["receipt"]
            self.assertEqual(s["hit"]["feed-hit"],"Third")
            self.assertEqual(s["hit"]["locked-hit"],"Third")
            e = {event["step"]:event for event in r["events"]}
            self.assertEqual(s["same"], {"moved-id":True, "reused-id":False})
            self.assertEqual(got["after-move"], ["Alpha"])
            self.assertFalse(got["after-remove"] or got["after-reuse"])
            for step in ("after-remove","after-reuse"):
                self.assertEqual(e[step]["status"], -25202)
            def first_at(step):
                return next(button for button in e[step]["buttons"] if button["name"] == "First")
            self.assertFalse(first_at("manual-reveal")["enabled"])
            self.assertTrue(first_at("moved")["enabled"])
            if e["visible-again"]["status"] == -25202:
                self.assertFalse(got["visible-again"])
            else:
                self.assertEqual(got["visible-again"],["First"])
            for step, expected in (("target-press","Target"),("target-pointer","Target"),("neighbor-pointer","Neighbor"),
                                  ("partial-press","Second"),("last-pointer","Target")):
                self.assertEqual(got[step],[expected])
            self.assertFalse(got["locked-hidden"] or got["locked-visible"])
            rune = r["engine"] == "rune"
            fired = rune and r["policy"] == "before"
            self.assertEqual(got["retained-press"], ["First"] if fired else [])
            self.assertEqual(got["hidden-second"], ["Second"] if fired else [])
            self.assertEqual(s["hit"]["post-hit"], "First" if rune and not fired else "Third")
            self.assertEqual(got["confirm"], ["First"] if rune else [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
