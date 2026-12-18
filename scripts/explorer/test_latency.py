"""Reject attribution across window, worker and mailbox boundaries."""

from pathlib import Path
from unittest import TestCase

from latency import frame_starts, intervals, split
from windows import collect, events

RAW = Path(__file__).resolve().parent / "raw" / "latency"


class Latency(TestCase):
    def test_optional_rune_frame_boundaries(self):
        for row in frame_starts(RAW):
            self.assertEqual(row["wake_to_poll"],
                             row["wake_to_last_event"] + row["last_event_to_draw"] +
                             row["draw_to_acquire"] + row["acquire"] + row["acquired_to_poll"])

    def test_partition(self):
        for r in split(RAW):
            if r["host"] == "gpui":
                self.assertEqual(r["built"] - r["accepted"],
                                 r["accept_to_apply"] + r["apply_to_delivery"] +
                                 r["delivery_to_build"] + r["build_to_built"])
            else:
                self.assertEqual(r["accepted"] - r["published"],
                                 r["publish_to_wake"] + r["wake_to_poll"] +
                                 r["poll_to_drain"] + r["drain_to_accept"])

    def test_broken_trace(self):
        for host, stage, key in (
            ("gpui", "delivery_done", "worker"),
            ("gpui", "build_entry", "window"),
            ("rune", "wake_request", "provider"),
            ("rune", "mailbox_drain", "provider"),
            ("rune", "poll_entry", "renderer"),
        ):
            with self.subTest(host=host, stage=stage):
                row = next(r for r in collect(RAW, trace=True) if r["host"] == host)
                log = list(events((RAW / f"{host}.log").read_text().splitlines()))
                for event in log:
                    if event["stage"] == stage:
                        event[key] = "unrelated"
                with self.assertRaises(ValueError):
                    intervals(row, log)
