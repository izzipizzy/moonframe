"""Check weighting and pairing against recorded reader and Rune observations."""
import csv
import io
from pathlib import Path
from statistics import median
import tempfile
import unittest

from benchmark_archive import HERE, TABLES, tables
from benchmark_series import burst_positions
from controlled import alternating_windows, service_pairs


class PairedMeasurements(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows = list(csv.DictReader(io.StringIO(tables()[TABLES / "comparisons.csv"])))

    def test_alternating_reader_preserves_within_process_pairing(self):
        rows = {(row["host"], row["metric"]): row for row in self.rows
                if row["study"] == "reader-alternate" and row["condition"] == "candidate-minus-baseline-warm"}
        raw = HERE / "raw/reader-alternate"
        with (raw / "launches.csv").open() as f:
            launches = list(csv.DictReader(f))
        with (raw / "samples.csv").open() as f:
            samples = {(r["host"], r["launch"], r["draw"]): r for r in csv.DictReader(f)}
        with (raw / "pairs.csv").open() as f:
            pairs = [r for r in csv.DictReader(f) if r["metric"] == "read"]
        self.assertEqual(set(rows), {(r["host"], r["metric"]) for r in launches}
                          | {(r["host"], "post_to_marker") for r in pairs})
        for (host, metric), row in rows.items():
            if metric == "post_to_marker":
                times = {}
                for pair in pairs:
                    if pair["host"] != host:
                        continue
                    launch = pair["launch"]
                    a, b = [samples[host, launch, pair[k]] for k in ("a_draw", "b_draw")]
                    dt = int(b["display_us"]) - int(b["post_us"]) - int(a["display_us"]) + int(a["post_us"])
                    times.setdefault(launch, []).append(dt)
                expected = list(map(median, times.values()))
            else:
                expected = [-float(r["saved_us"]) for r in launches if r["host"] == host and r["metric"] == metric]
            self.assertEqual(int(row["n"]), len(expected))
            self.assertAlmostEqual(float(row["center"]), median(expected))

    def test_service_times_stay_in_their_own_blocks(self):
        rows = {r["condition"]: r for r in self.rows if r["study"] == "drain-control" and r["metric"] == "queue"}
        with (HERE / "drain-control/trials.csv").open() as f:
            times = {(r["service_ms"], r["block"], r["arm"]): float(r["queue_us"]) for r in csv.DictReader(f)}
        for ms in {s for s, _, _ in times}:
            values = [times[ms, i, "candidate"] - t for (s, i, arm), t in times.items() if s == ms and arm == "base"]
            row = rows[f"candidate-minus-base-service-{ms}ms"]
            self.assertEqual(int(row["n"]), len(values))
            self.assertAlmostEqual(float(row["center"]), median(values))

    def test_missing_and_repeated_trials_are_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "samples.csv"
            for name, check in (("raw/reader-alternate/samples.csv", alternating_windows),
                                ("drain-control/trials.csv", service_pairs)):
                lines = (HERE / name).read_text().splitlines(keepends=True)
                for bad in (lines[:-1], lines + lines[-1:]):
                    path.write_text("".join(bad))
                    with self.assertRaises(ValueError):
                        check(path)

    def test_reader_results_keep_inner_clocks_separate_from_clean_builds(self):
        raw = HERE / "raw/reader-replay"
        rows = {(r["condition"], r["metric"]): r for r in self.rows if r["study"] == "reader-replay"}
        with (raw / "summary.csv").open() as source:
            for item in csv.DictReader(source):
                mode = item["profile"]
                key = f"{mode}-{item['arm']}-dense-96-4"
                actual = rows[key, item["metric"]]
                self.assertEqual(actual["n"], item["n"])
                self.assertEqual(float(actual["center"]), float(item["median"]))
                self.assertEqual(actual["unit"], "count" if item["metric"] == "tables" else "us")
                if mode == "clean":
                    self.assertNotIn((key, "fields"), rows)
                    self.assertTrue(actual["source"].endswith("/clean.csv"))

    def test_rune_deltas_pair_within_blocks(self):
        rows = {(r["study"], r["metric"], r["condition"]): r for r in self.rows}
        for study, metric in (("drain-window", "up_send"), ("drain-async", "up_finish")):
            with (HERE / study / "trials.csv").open() as source:
                times = {(r["condition"], r["block"]): float(r[metric + "_us"]) for r in csv.DictReader(source)}
            for hold in ("short", "long"):
                values = [times[f"candidate-{hold}", i] - t for (arm, i), t in times.items() if arm == f"base-{hold}"]
                delta = rows[study, metric, f"candidate-minus-base-{hold}"]
                self.assertEqual(int(delta["n"]), len(values))
                self.assertAlmostEqual(float(delta["center"]), median(values))

    def test_reader_hosts_weight_launches_equally(self):
        raw = HERE / "raw/reader-hosts"
        rows = {(r["host"], r["condition"]): r for r in self.rows
                if r["study"] == "reader-hosts" and r["metric"] == "read"}
        with (raw / "pairs.csv").open() as source:
            pairs = list(csv.DictReader(source))
        for host in ("gpui", "rune"):
            expected = [float(p["candidate_us"]) - float(p["baseline_us"]) for p in pairs if p["host"] == host]
            row = rows[host, "candidate-minus-baseline-warm"]
            self.assertEqual(row["unit"], "us")
            self.assertEqual(int(row["n"]), len(expected))
            self.assertAlmostEqual(float(row["center"]), median(expected))

    def test_reader_pairs_weight_processes_equally(self):
        rows = {r["condition"]: r for r in self.rows if r["study"] == "reader-paired"}
        for name, first, second, suffixes in (
            ("processes", "baseline", "candidate", [""]),
            ("control_processes", "first", "second", ["-AA", "-BB"]),
        ):
            with (HERE / f"raw/reader-paired/{name}.csv").open() as source:
                launches = list(csv.DictReader(source))
            for suffix in suffixes:
                values = [float(r[second + "_us"]) - float(r[first + "_us"])
                          for r in launches if not suffix or r["order"] == suffix[1:]]
                row = rows[f"{second}-minus-{first}-warm{suffix}"]
                self.assertEqual(int(row["n"]), len(values))
                self.assertAlmostEqual(float(row["center"]), median(values))

    def test_stream_deltas_pair_windows(self):
        rows = {r["metric"]: r for r in self.rows
                if r["study"] == "drain-stream" and r["condition"] == "candidate-minus-base-stream"}
        with (HERE / "drain-stream/trials.csv").open() as source:
            trials = {(r["block"], r["arm"]): r for r in csv.DictReader(source)}
        for key, unit in (("early", "count"), ("up_send_us", "us"), ("idle_commits", "count")):
            values = [float(trials[i, "candidate"][key]) - float(r[key]) for (i, arm), r in trials.items() if arm == "base"]
            row = rows[key.removesuffix("_us")]
            self.assertEqual((row["unit"], int(row["n"])), (unit, len(values)))
            self.assertAlmostEqual(float(row["center"]), median(values))

    def test_burst_wait_is_measured_between_dispatch_and_start(self):
        rows = {r["condition"]: r for r in self.rows
                if r["study"] == "drain-stream" and r["metric"] == "wait"}
        with (HERE / "drain-stream/events.csv").open() as source:
            events = list(csv.DictReader(source))
        for position in range(1, 9):
            waits = {(r["block"], r["seq"], r["arm"]): float(r["up_start_us"]) - float(r["up_send_us"])
                     for r in events if int(r["seq"]) in (position, position+8)}
            changes = [waits[b, seq, "candidate"]-v for (b, seq, arm), v in waits.items() if arm == "base"]
            row = rows[f"candidate-minus-base-position-{position}"]
            self.assertEqual(int(row["n"]), len(changes))
            self.assertAlmostEqual(float(row["center"]), median(changes))

    def test_burst_rejects_missing_and_duplicate_actions(self):
        lines = (HERE / "drain-stream/events.csv").read_text().splitlines(keepends=True)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.csv"
            for bad in (lines[:-1], lines + lines[-1:]):
                path.write_text("".join(bad))
                with self.assertRaises(ValueError):
                    burst_positions(path)


if __name__ == "__main__":
    unittest.main()
