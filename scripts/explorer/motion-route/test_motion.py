"""Offline checks on genuine guest captures and controlled changes to their metadata."""
import hashlib
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from report import HERE, KIT, driver, groups, paired, records, trials, verify


class Motion(unittest.TestCase):
    def test_stage(self):
        # Rebuild the exact capture sources without a macOS guest or executable binaries.
        hashes = verify()
        with tempfile.TemporaryDirectory() as d:
            stage = Path(d) / "guest"
            subprocess.run([sys.executable, "-B", KIT / "frame-delivery/stage.py", stage], check=True)
            subprocess.run([sys.executable, "-B", "frames.py", "stage"], cwd=stage, check=True)
            for f in stage.rglob("*"):
                if f.is_file():
                    self.assertEqual(hashlib.sha256(f.read_bytes()).hexdigest(), hashes[str(f.relative_to(stage))])
        self.assertEqual(subprocess.check_output([sys.executable, "-B", HERE / "report.py"]),
                         (HERE / "trials.csv").read_bytes())

    def test_different_rule_same_click(self):
        source = (KIT / "startup-phases/click.luau").read_bytes()
        original = driver["fixture"](source, "default")
        changed = driver["fixture"](source, "none")
        self.assertEqual(source, original)
        self.assertEqual(changed.count(b'transition = "none"'), 1)
        self.assertEqual(changed.replace(b', transition = "none"', b""), original)
        data = dict(groups())
        for host in ("gpui", "rune"):
            for mode in ("none", "default"):
                cases = data[f"{host}-{mode}"]
                positions = [list(driver["order"](i)).index((host, mode)) for i in cases]
                self.assertEqual(sorted(positions), sorted(list(range(4)) * 2))
            for i, sample in data[host + "-none-minus-" + host + "-default"].items():
                for key in ("first_callback", "threshold_callback", "exact_callback"):
                    self.assertEqual(sample[key], data[host + "-none"][i][key] - data[host + "-default"][i][key])

    def test_sample_identity_and_color(self):
        for _, _, _, row, _, indices in paired():
            first, threshold, exact = indices
            changes = [i for i, sample in enumerate(row["frames"]) if i and sample[7]]
            self.assertEqual(first, changes[0])
            hits = [i for i, f in enumerate(row["frames"]) if f[2] <= 90 and f[3] >= 200 and f[6] <= 90]
            self.assertEqual(threshold, hits[0])
            last_other = max(i for i, f in enumerate(row["frames"]) if f[1:7] != [0, 0, 255, 255, 0, 0])
            self.assertEqual(exact, last_other + 1)

    def test_reject_mixed_fixture_or_duplicated_trial(self):
        data = records("paired")
        for bad in (dict(data[0], fixture=data[1]["fixture"]), dict(data[0], pid=data[1]["pid"]),
                    dict(data[0], hook=True), dict(data[0], style="none")):
            with self.assertRaises(ValueError):
                list(trials([bad, *data[1:]], range(8), verify()))


if __name__ == "__main__":
    unittest.main()
