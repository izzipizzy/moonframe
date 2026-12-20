"""Reproduce the archived pairs and reject damaged VM recordings."""

from io import StringIO
from pathlib import Path
from shutil import copytree
from tempfile import TemporaryDirectory
from unittest import TestCase

from inspection_latency import RAW, context, pairs, summarize, write


class InspectionLatency(TestCase):
    def test_archives_reproduce(self):
        for mode in ("pairs", "summary", "context"):
            with self.subTest(mode=mode):
                stream = StringIO()
                write(mode, None, stream)
                self.assertEqual(stream.getvalue(), (RAW / "live" / f"inspection-{mode}.csv").read_text())

    def test_matching_preserves_host_order_and_drops_warmups_only_in_summary(self):
        rows = list(pairs(RAW / "reader/vm"))
        self.assertEqual([r["sample"] for r in rows], list(range(6)) * 2)
        for row in rows:
            first = row["first"]
            for side in ("before", "after"):
                self.assertEqual(row[f"{side}_gpui_post_us"] < row[f"{side}_rune_post_us"],
                                 first == "gpui")
            self.assertEqual(row["after_gap_us"] - row["before_gap_us"],
                             row["gpui_delta_us"] - row["rune_delta_us"])
        stats = {s["metric"]: s for s in summarize(rows)}
        self.assertEqual(stats["after_gpui_visible_us"]["n"], 10)
        self.assertEqual(stats["after_gpui_visible_us"]["p50_us"], 64493.5)
        self.assertEqual(stats["rune_delta_us"]["gpui_first_p50_us"], 9802)
        self.assertEqual(stats["rune_delta_us"]["rune_first_p50_us"], -4100)

    def test_reject_unmatched_controls(self):
        with TemporaryDirectory() as tmp:
            folder = copytree(RAW / "windows", Path(tmp) / "run")
            target = folder / "gpui-before-a.txt"
            lines = target.read_text().splitlines()
            for column, value in ((2, "0"), (5, "0"), (7, "0.01")):
                with self.subTest(column=column), self.assertRaises(ValueError):
                    fields = lines[0].split()
                    fields[column] = value
                    target.write_text("\n".join([" ".join(fields), *lines[1:]]))
                    list(pairs(folder))
            target.write_text("\n".join(lines[:-1]))
            with self.assertRaises(ValueError):
                list(pairs(folder))
            # Both recordings remain individually valid, but run in the wrong order.
            peer = folder / "rune-before-a.txt"
            target.write_text(peer.read_text())
            peer.write_text("\n".join(lines))
            with self.assertRaisesRegex(ValueError, "reordered"):
                list(pairs(folder))

    def test_shared_preclick_window_needs_matching_worker(self):
        with TemporaryDirectory() as tmp:
            folder = copytree(RAW / "latency", Path(tmp) / "run")
            gpui, rune = context(folder)
            self.assertEqual(gpui["interval_start_us"], rune["interval_start_us"])
            self.assertEqual(gpui["interval_end_us"] - rune["interval_start_us"], 2_000_000)
            self.assertEqual(rune["stages"], "poll_entry observed_draw")
            path = folder / "rune.log"
            path.write_text(path.read_text().replace("ThreadId(8)", "ThreadId(24)", 1))
            with self.assertRaisesRegex(ValueError, "initial worker"):
                list(context(folder))
