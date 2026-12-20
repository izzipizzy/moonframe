"""Offline replay against captured guest data, including provenance and corruptions."""
import hashlib
from pathlib import Path
import runpy
import unittest

HERE = Path(__file__).resolve().parent
REPORT = runpy.run_path(str(HERE / "report.py"))
RAW = REPORT["RAW"]
decode = REPORT["decode"]
load = REPORT["load"]


def hashes(path):
    return {name: value for value, name in (line.split("  ", 1) for line in path.read_text().splitlines())}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class Peers(unittest.TestCase):
    def test_inputs(self):
        for name, value in hashes(RAW / "SHA256SUMS").items():
            self.assertEqual(digest(RAW / name), value, name)
        original = hashes(RAW.parent / "notify/payload.sha256")
        binaries = {"before": original["gpui"], "after": original["rune"]}
        for folder in [RAW, *(RAW / f"attempt{i}" for i in (1, 2, 3))]:
            inputs = hashes(folder / "payload.sha256")
            for name, value in inputs.items():
                if name in binaries:
                    self.assertEqual(binaries[name], value)
                elif name == "app/providers/echo/provider.toml":
                    self.assertEqual(digest(HERE.parent / "drain-async/provider.toml.txt"), value)
                elif name == "app/providers/echo/worker.py":
                    self.assertEqual(digest(HERE / "worker.py"), value)
                else:
                    file = name.replace("/", "-") + ".txt"
                    self.assertEqual(digest((folder if (folder/file).exists() else RAW)/file), value, name)
            for name in ["pilot", "first"] if folder == RAW else ["pilot"]:
                self.assertIn(digest(folder / (name+".jsonl")), (folder / (name+".log")).read_text())
        self.assertIn("animation_speed = 0,", (RAW/"app-style.luau.txt").read_text())
        self.assertIn("restored", (RAW/"finish.log").read_text())
        self.assertTrue((RAW/"finish.log").read_text().rstrip().endswith("suspended\nreleased"))

    def test_pilots_separate(self):
        for i, failure in enumerate(("focus", "open", "open"), 1):
            row, = load(f"attempt{i}/pilot.jsonl")
            self.assertEqual((row["block"], row["failure"]), (-1, failure))
            with self.assertRaises(ValueError):
                decode(row)
        row, = load("pilot.jsonl")
        self.assertEqual(decode(row)[0]["block"], -1)

    def test_csv_and_coverage(self):
        trials, events = REPORT["campaign"]()
        for rows, file in ((trials, "trials.csv"), (events, "events.csv")):
            self.assertEqual(REPORT["table"](rows).encode(), (HERE/file).read_bytes())
        for trial in trials:
            self.assertEqual(trial["late"], 0)
            self.assertGreaterEqual(trial["quiet_us"], 1_300_000)
        for event in events:
            changed = event["kind"] in ("send", "provider")
            self.assertEqual(event["main_updates"], changed)
            self.assertEqual(event["peer_updates"], changed)
            if event["late"]:
                self.assertEqual(event["kind"], "provider")

    def test_detect_unfocused_or_duplicate_click(self):
        row = load("first.jsonl")[1]
        down = next(m for m in row["metal"] if m[:2] == ["down", 104])
        down[4] = 0
        with self.assertRaisesRegex(ValueError, "key window"):
            decode(row)
        down[4] = 1
        row["metal"].append(down)
        row["lines"] += 1
        with self.assertRaisesRegex(ValueError, "receipt count"):
            decode(row)

    def test_detect_missing_peer_change(self):
        row = load("first.jsonl")[1]
        click = row["events"][1]
        peer = {n for k, n, t, a, _ in row["metal"] if k == "size" and a == 840
                and click["post"][1] <= t < click["end"]}
        for m in row["metal"]:
            if m[0] == "complete" and m[1] in peer:
                m[4] = 0xff00ff
        with self.assertRaisesRegex(ValueError, "missing result"):
            decode(row)

    def test_detect_wrong_provider(self):
        row = load("first.jsonl")[0]
        row["worker"][0][2]["from"] = "shell"
        with self.assertRaisesRegex(ValueError, "provider origin"):
            decode(row)

    def test_detect_wrong_wake(self):
        row = load("first.jsonl")[1]
        next(v for v in row["notify"] if v[1] == 0)[1:] = [1, 2]
        with self.assertRaisesRegex(ValueError, "sibling wake"):
            decode(row)


if __name__ == "__main__":
    unittest.main()
