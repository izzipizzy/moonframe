"""Exercise the join against real recorded frames and damaged copies."""

from pathlib import Path
from shutil import copytree
from tempfile import TemporaryDirectory
from unittest import TestCase

from windows import clicks, collect, events, join

RAW = Path(__file__).resolve().parent / "raw" / "windows"


class Attribution(TestCase):
    def test_each_host_reuses_counters_across_workers(self):
        rows = list(collect(RAW, trace=True))
        for host in ("gpui", "rune"):
            starts = [r for r in rows if r["host"] == host and r["sample"] == 0]
            self.assertEqual([(r["request"], r["generation"]) for r in starts],
                             [("2", "2"), ("2", "2")])
            self.assertNotEqual(starts[0]["worker"], starts[1]["worker"])

    def test_missing_or_ambiguous_chain(self):
        sample = next(clicks(RAW / "gpui-first.txt"))
        log = list(events((RAW / "gpui.log").read_text().splitlines()))
        for stage, field, value in (
            ("receive", "dispatch", "None"),
            ("ready", "worker", "None"),
            ("applied", "generation", "1"),
            ("started", "at_us", str(sample["posted_us"])),
            ("observed_draw", "rows", "1"),
            ("observed_draw", "worker", "Some(ThreadId(21))"),
        ):
            with self.subTest(stage=stage, field=field):
                changed = [dict(r, **{field: value}) if r["stage"] == stage else r for r in log]
                with self.assertRaises(ValueError):
                    join(sample, changed, "gpui")

    def test_changed_peer_or_missing_restart(self):
        with TemporaryDirectory() as folder:
            root = copytree(RAW, Path(folder) / "windows")
            path = root / "rune-before-a.txt"
            path.write_text(path.read_text().replace(" 0.00000\n", " 0.00300\n", 1))
            with self.assertRaisesRegex(ValueError, "invalid sample"):
                list(collect(root, trace=False))
            log = root / "rune.log"
            log.write_text(log.read_text().replace("ThreadId(24)", "ThreadId(8)"))
            with self.assertRaisesRegex(ValueError, "distinct lifetimes"):
                list(collect(root, trace=True))
