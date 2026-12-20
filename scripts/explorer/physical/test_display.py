"""Exercise the recorded dual display run and reject damaged or unrelated traces."""

import csv
from io import StringIO
from pathlib import Path
from unittest import TestCase

from analyze import bracket, joined, load, read, summary, us

ROOT = Path(__file__).resolve().parent
RAW = ROOT / "targets.csv"


class Display(TestCase):
    @classmethod
    def setUpClass(cls):
        with RAW.open() as f:
            cls.groups = read(f)

    def test_recorded_clocks(self):
        self.assertEqual(set(self.groups), {1, 3})
        for display, rows in self.groups.items():
            stats = summary(rows)
            self.assertEqual(stats["callbacks"], 1801 if display == 1 else 1800)
            self.assertEqual(stats["video_steps"], {1: len(rows) - 1})
            self.assertEqual(stats["late_entries"], 0)
            self.assertAlmostEqual(stats["target_hz"]["median"], 120, delta=.05)
            self.assertGreater(stats["entry_us"]["p95"], stats["target_us"]["p95"])

    def test_video_slots_and_late_callback(self):
        rows = self.groups[1]
        # Withhold two real callbacks, then delay the following entry to its deadline.
        delayed = dict(rows[3], entry=rows[3]["target"])
        stats = summary([rows[0], delayed])
        self.assertEqual(stats["missing_slots"], 2)
        self.assertEqual(stats["late_entries"], 1)

    def test_truncated_or_invalid(self):
        with RAW.open() as f:
            rows = list(csv.DictReader(f))
        for bad in (rows[:-1], rows[1:], rows[:len(self.groups[1])]):
            with self.assertRaises(ValueError):
                read(serialize(bad))
        for field, value in (("target", rows[0]["target"]), ("now_flags", 0), ("target_flags", 2),
                             ("period", 0), ("denom", 0), ("video", int(rows[1]["video"]) + 1)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                read(serialize([rows[0], dict(rows[1], **{field: value}), *rows[2:]]))

    def test_target_boundaries(self):
        rows = self.groups[3][:5]
        times = [round(us(r, r["target"])) for r in rows]
        result = bracket(times, times[1], times[3])
        self.assertEqual(result["observed_targets"], 2)
        self.assertEqual(result["since_target_us"], 0)
        self.assertEqual(result["until_target_us"], times[4] - times[3])
        self.assertEqual(bracket(times, times[0], times[1] - 1)["observed_targets"], 0)
        with self.assertRaises(ValueError):
            bracket(times, times[0], times[-1])

    def test_no_cross_run_or_ambiguous_joins(self):
        for host in ("gpui", "rune"):
            path = ROOT.parent / "raw" / "latency" / f"{host}-first.txt"
            with self.assertRaisesRegex(ValueError, "single active display"):
                list(joined(self.groups, path))
            with self.assertRaisesRegex(ValueError, "clocks disagree"):
                list(joined({1: self.groups[1]}, path))

    def test_single_display_vm_coverage(self):
        raw = ROOT.parent / "raw" / "reader" / "vm"

        def counts(name):
            groups = load(raw / f"{name}.csv.gz")
            return [r["observed_targets"] for r in joined(groups, raw / f"{name}.txt")]

        self.assertEqual(counts("rune-before-b"), [5, 3, 4, 3, 3, 3])
        self.assertEqual(counts("rune-after-a"), [4, 3, 3, 3, 3, 3])
        self.assertEqual(counts("gpui-check1"), [3, 4, 4])
        self.assertEqual(counts("gpui-check2"), [3, 3, 8])
        self.assertEqual(counts("rune-clock"), [4, 3, 3])
        for stem in ("gpui-clock", "gpui-before-a", "rune-after-b", "rune-before-a"):
            with self.assertRaisesRegex(ValueError, "missing slots"):
                counts(stem)
        for stem in ("gpui-after-a", "gpui-after-b", "gpui-before-b"):
            with self.assertRaisesRegex(ValueError, "outside target coverage"):
                counts(stem)


def serialize(rows):
    stream = StringIO()
    writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
    writer.writeheader()
    writer.writerows(rows)
    stream.seek(0)
    return stream
