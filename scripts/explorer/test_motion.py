"""Cross-check the new experiments against the original positional replay."""
import csv
from pathlib import Path
from unittest import TestCase


HERE = Path(__file__).resolve().parent


def read(path):
    with (HERE / path).open() as source:
        return list(csv.DictReader(source))


class Motion(TestCase):
    def test_semantic_identity_removes_only_the_avatar_differences(self):
        frames = read("identity/frames.csv")
        slots = [r for r in frames if r["identity"] == "slot"]
        keyed = [r for r in frames if r["identity"] == "key"]
        self.assertEqual(frames, slots + keyed)
        for row, eager, stock in zip(slots, read("rune-bounds/scene.csv"),
                                     read("rune-bounds/stock/scene.csv"), strict=True):
            for name in ("frame", "instances", "labels"):
                self.assertEqual(row[name], eager[name])
                self.assertEqual(row[name], stock[name])
            self.assertEqual(row["eager"], eager["eager_paint"])
            self.assertEqual(row["stock"], stock["stock_paint"])
            self.assertEqual(row["narrow"], eager["indexed_paint"])
        self.assertTrue(keyed)
        for i, row in enumerate(keyed, 1):
            self.assertEqual(int(row["frame"]), i)
            self.assertEqual(row["eager"], row["narrow"])
        self.assertEqual(keyed[-1]["eager"], slots[-1]["eager"])
        self.assertEqual([r["frame"] for r in slots if r["stock"] != r["narrow"]],
                         [r["frame"] for r in keyed if r["stock"] != r["narrow"]])

    def test_checked_gpui_preserves_geometry_and_budget_warning(self):
        self.assertEqual(read("gpui-safe/geometry.csv"), read("gpui-bounds/geometry.csv"))
        full, current = read("gpui-safe/stress.csv")
        self.assertEqual(full["diagnostic_path"], current["diagnostic_path"])
        self.assertEqual(full["reached"], current["reached"])
        self.assertGreater(int(current["deferred"]), 0)
        self.assertGreater(int(current["eager"]), 0)
        for r in read("gpui-safe/fallback.csv"):
            expect = r["mode"] == "current" and r["case"] == "plain"
            self.assertEqual(r["deferred"], str(expect).lower())
            self.assertEqual(int(r["native"]) < int(r["built"]), expect)

    def test_refilling_before_the_edge_recovers_missing_hits(self):
        gaps = {r["frame"] for r in read("rune-scroll/visible.csv")
                if r["variant"] == "eager" and r["absent_rows"]}
        self.assertTrue(gaps)
        clicks = read("rune-scroll/click.csv")
        old = [r for r in clicks if r["variant"] == "eager"]
        new = [r for r in clicks if r["variant"] == "early-eager"]
        self.assertEqual(gaps, {r["frame"] for r in old if r["effects"] == "0"})
        for before, after in zip(old, new, strict=True):
            self.assertEqual(after, {**before, "variant": "early-eager", "effects": "1"})
