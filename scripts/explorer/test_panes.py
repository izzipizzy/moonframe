"""Exercise the pane report against the recorded host traces."""
from contextlib import redirect_stdout
from io import StringIO
from unittest import TestCase

import panes


class PaneWork(TestCase):
    def test_reproduce_tables(self):
        output = StringIO()
        with redirect_stdout(output):
            panes.report()
        path = panes.HERE.parents[1] / "plans" / "pane-measurements.md"
        self.assertEqual(output.getvalue(), path.read_text())

    def test_reject_different_work_or_missing_events(self):
        for path, check, case, changes in (
            (panes.GPUI, panes.gpui, "right", {
                "left_constructed": "0", "left_mount_ms": "nan", "left_items_ms": "999",
                "views": "0", "avatars": "0", "left_shown": "0", "mode": "invalid",
            }),
            (panes.RUNE, panes.rune, "left", {
                "right_nodes": "0", "right_rows": "0", "right_rows_ms": "999",
                "right_ms": "inf", "commits": "0", "views": "0",
            }),
            (panes.RUNE, panes.rune, "settled", {
                "commits": "1", "left_rows": "1", "view_ms": "1", "live": "2",
            }),
        ):
            rows = panes.samples(path)
            with self.assertRaises(ValueError):
                check(rows[:-1])
            index = next(i for i, r in enumerate(rows) if r["case"] == case)
            for key, value in changes.items():
                corrupted = rows.copy()
                corrupted[index] = {**rows[index], key: value}
                with self.subTest(path=path, key=key), self.assertRaises(ValueError):
                    check(corrupted)

    def test_previous_bounds_miss_newly_exposed_rows(self):
        rows = panes.samples(panes.GPUI.with_name("growth.csv"))
        self.assertEqual([(r["mode"], r["step"], r["owner"]) for r in rows], [
            (mode, step, owner) for mode in ("full", "trim")
            for step in ("grow", "retry") for owner in panes.SIDES
        ])
        reference = {}
        for r in rows:
            owner = r["owner"]
            geometry = r["first"], r["expected"]
            self.assertEqual(reference.setdefault(owner, geometry), geometry)
            observed, expected = int(r["observed"]), int(r["expected"])
            self.assertGreater(observed, 0)
            if (r["mode"], r["step"]) == ("trim", "grow"):
                self.assertLess(observed, expected)
            else:
                self.assertEqual(observed, expected)
