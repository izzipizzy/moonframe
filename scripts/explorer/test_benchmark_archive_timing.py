"""Check display pairing independently against real clock and selection records."""
import csv
from io import StringIO
from pathlib import Path
from statistics import median
import tempfile
import unittest

from benchmark_series import HERE, read_csv
from controlled import service_windows
from reader_timing import STUDIES, matched_clicks, spacing, timing


def samples(study):
    return HERE / "raw" / study / "samples.csv"


class DisplayTiming(unittest.TestCase):
    def test_motion_pairs_match_release_records(self):
        source = HERE / "drain-identity"
        events = read_csv((source / "events.csv").read_text())
        actual = {}

        def emit(study, scope, host, name, metric, unit, stats, path):
            self.assertEqual(path, source / "trials.csv")
            if metric == "clear_two":
                self.assertEqual(unit, "count")
                actual[name] = stats

        service_windows(emit, "drain-identity", "motion", ("0", "1"), ("control", "motion"), 4)
        for ms in {r["service_ms"] for r in events}:
            blocks = {r["block"] for r in events if r["service_ms"] == ms}
            changes = []
            for block in blocks:
                pair = [r for r in events if r["service_ms"] == ms and r["block"] == block]
                changes.append(sum(1 if r["motion"] == "1" else -1 for r in pair
                                   if r["size"] == "2" and r["flags"] == "0"))
            count, low, mid, _, high = actual[f"motion-minus-control-service-{ms}ms"]
            self.assertEqual((count, low, mid, high), (len(blocks), min(changes), median(changes), max(changes)))

    def test_use_the_previous_marker_in_the_same_process(self):
        raw = {}
        for study in STUDIES:
            for r in read_csv(samples(study).read_text()):
                raw[study, r["host"], r["launch"], int(r["draw"])] = r
        seen = set()
        for pair in read_csv(spacing()):
            prefix = pair["study"], pair["host"], pair["launch"]
            self.assertEqual(abs(int(pair["a_draw"]) - int(pair["b_draw"])), 2)
            gaps = []
            for arm in "AB":
                n = int(pair[arm.lower()+"_draw"])
                key = (*prefix, n)
                r = raw[key]
                self.assertEqual(r["arm"], arm)
                self.assertEqual(r.get("target_ns", ""), pair["target_ns"])
                self.assertNotIn(key, seen)
                seen.add(key)
                gaps.append(float(r["post_us"]) - float(raw[*prefix, n-1]["display_us"]))
            self.assertAlmostEqual(gaps[1]-gaps[0], float(pair["post_gap_delta_us"]), places=5)
            self.assertAlmostEqual(float(pair["marker_gap_delta_us"]) - float(pair["post_gap_delta_us"]),
                                   float(pair["total_delta_us"]), places=5)
        self.assertEqual(seen, {key for key,r in raw.items() if r["phase"] == "warm"})

    def test_independent_process_votes(self):
        rows = {}
        def emit(study, scope, host, name, metric, unit, stats, path):
            self.assertEqual((scope, unit, path), ("guest", "us", samples(study)))
            rows[study, host, name, metric] = stats

        timing(emit)
        path = HERE / "raw/reader-display/launches.csv"
        launches = read_csv(path.read_text())
        for host, metric in {(r["host"], r["metric"]) for r in launches}:
            group = [-float(r["saved_us"]) for r in launches if r["host"] == host and r["metric"] == metric]
            count, _, mid, _, _ = rows["reader-display", host, "candidate-minus-baseline-warm", metric]
            self.assertEqual(count, len(group))
            self.assertAlmostEqual(mid, median(group), places=4)
        for r in read_csv(samples("reader-offset").read_text()):
            if r["phase"] == "warm":
                self.assertIn(("reader-offset", r["host"], "candidate-offset-"+r["target_ns"]+"ns", "total"), rows)

    def test_reject_repeated_window_and_misjoined_measurements(self):
        data = read_csv(samples("reader-offset").read_text())
        warm = next(r for r in data if r["phase"] == "warm")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "samples.csv"
            for key, value in (("draw","0"), ("post_us","0"), ("read_marker_us","0"),
                               ("target_ns","1"), ("selected","0"), ("view_us","nan")):
                with self.subTest(key=key):
                    stream = StringIO()
                    writer = csv.DictWriter(stream, fieldnames=data[0])
                    writer.writeheader()
                    writer.writerows({**r, key:value} if r is warm else r for r in data)
                    path.write_text(stream.getvalue())
                    with self.assertRaises(ValueError):
                        list(matched_clicks(path, "reader-offset"))


if __name__ == "__main__":
    unittest.main()
