"""Verify the three independent samples and their common provenance."""
import itertools
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from report import HERE, BLOCKS, driver, manifest, paired, records, trials, verify
from stage import stage


class Siblings(unittest.TestCase):
    def test_inputs_and_offline_table(self):
        hashes = verify()
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "stage"
            stage(path)
            rebuilt = manifest(path / "stage.sha256")
            self.assertEqual(rebuilt, {k: v for k, v in hashes.items()
                                       if k not in {"rune-parallel", "gpui-parallel", "pixel",
                                                    "pilot.jsonl", "paired.jsonl"}})
        self.assertEqual(subprocess.check_output([sys.executable, "-B", HERE / "report.py"]),
                         (HERE / "trials.csv").read_bytes())

    def test_rotate_all_positions_on_both_hosts(self):
        output = paired()
        for host in ("gpui", "rune"):
            orders = []
            for block in BLOCKS:
                rows = [row for row in output if row["block"] == block and row["host"] == host]
                self.assertEqual(len({row["pid"] for row in rows}), 1)
                self.assertEqual(len({row["dispatch"] for row in rows}), 1)
                orders.append(tuple(row["style"] for row in rows))
            self.assertCountEqual(orders, itertools.permutations(driver["STYLES"]))

    def test_observed_fill_policy_by_row(self):
        rows = paired()
        for row in rows:
            if row["style"] == "instant" or (row["host"], row["style"]) == ("gpui", "default"):
                self.assertEqual(row["first_id"], row["exact_id"])
            elif row["host"] == "gpui" or row["block"] != 0:
                self.assertGreater(row["intermediate_samples"], 0)
            else:
                self.assertEqual(row["intermediate_samples"], 0)
        for record in records("paired"):
            if record["host"] == "rune-parallel":
                a, b = (9 * record["policies"].index(s) for s in ("default", "fade"))
                for sample in record["rows"]:
                    self.assertEqual(sample[a:a+9], sample[b:b+9])
        self.assertTrue(any(r["first_callback"] < r["broad_callback"] for r in rows))

    def test_reject_mixed_policy_and_buffer(self):
        for variant in ("order", "clock", "grid"):
            with self.subTest(variant=variant):
                data = records("paired")
                if variant == "order":
                    data[1]["policies"].reverse()
                elif variant == "clock":
                    data[0]["rows"][1][9] += 1
                else:
                    data[0]["rows"][0][18+1] = 0
                with self.assertRaises(ValueError):
                    list(trials(data, BLOCKS, verify()))


if __name__ == "__main__":
    unittest.main()
