"""Cross-check the recorded viewport, workload and motion evidence."""
import csv
from pathlib import Path
from unittest import TestCase

HERE = Path(__file__).resolve().parent
RUNE = HERE / "rune-bounds"


def read(path):
    with path.open() as source:
        return list(csv.DictReader(source))


class Bounds(TestCase):
    def test_gpui_window_and_container_agree(self):
        controls = read(HERE / "clip/controls.csv")
        geometry = read(HERE / "gpui-bounds/geometry.csv")
        expected = {}
        for mode in ("current", "full"):
            for owner in ("left", "right"):
                for step in ("grow", "shrink", "expand", "retry"):
                    height = 384 if step == "shrink" else 640
                    full = height // 64
                    native = full + 1 if mode == "current" else 39
                    markers = full + int(owner == "right")
                    expected[mode, owner, step] = (height, markers, native)
                    if step in ("expand", "shrink"):
                        controls.remove(dict(current=str(mode == "current").lower(),
                                             owner=owner, full_rows=str(full),
                                             built="39", native=str(native)))
        self.assertFalse(controls)
        for r in geometry:
            key = r["mode"], r["owner"], r["step"]
            self.assertEqual(expected.pop(key), tuple(int(r[k]) for k in ("height", "markers", "native")))
        self.assertFalse(expected)

    def test_rune_counts_all_commits(self):
        for mode, per_commit in (("eager", 39), ("stock", 31), ("indexed", 10)):
            cases = ("right", "left", "invalidate", "clean", "settled", "forced")
            expected = {(str(b), str(s), c) for b in (1, 2) for s in range(16) for c in cases}
            for r in read(RUNE / mode / "raw.csv"):
                case = r["case"]
                expected.remove((r["batch"], r["sample"], case))
                commits = int(case in cases[:3]) + int(case == "right" and mode == "indexed")
                self.assertEqual(int(r["views"]), int(case in ("right", "left")))
                self.assertEqual(int(r["commits"]), commits)
                for side in ("left", "right"):
                    self.assertEqual(int(r[f"{side}_rows"]), commits * per_commit)
            self.assertFalse(expected)

    def test_rune_draw_differences_explain_each_divergent_frame(self):
        reference = read(RUNE / "scene.csv")
        for mode, folder, size, frames in (
            ("eager", RUNE, [32, 32], range(4, 41)),
            ("stock", RUNE / "stock", [400, 64], range(5, 18)),
        ):
            changes = read(folder / "changes.csv")
            changed = {int(r["frame"]) for r in changes}
            self.assertEqual(changed, set(frames))
            for r in changes:
                self.assertEqual(r["field"], "fill")
                self.assertEqual(list(map(float, r["rect"].split(",")))[2:], size)
                self.assertNotEqual(r[mode], r["indexed"])
            for i, (a, b) in enumerate(zip(reference, read(folder / "scene.csv"), strict=True), 1):
                self.assertEqual(int(b["frame"]), i)
                for key in ("frame", "instances", "labels", "indexed_paint"):
                    self.assertEqual(a[key], b[key])
                self.assertEqual(i in changed, b[f"{mode}_paint"] != b["indexed_paint"])
            self.assertGreater(len(reference), max(changed))
