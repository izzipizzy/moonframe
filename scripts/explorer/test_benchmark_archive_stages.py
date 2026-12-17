"""Cross-check the studies against the individual observed events."""
from collections import defaultdict
from statistics import median
import unittest

from benchmark_series import HERE, read_csv
from controlled import binding_costs, motion_costs, peer_costs, present_costs, repeat_costs, wake_costs
from reader_timing import timing
from serial_service import SOURCE, replay_window, service_table


class Stages(unittest.TestCase):
    def test_window_counts_and_deadlines(self):
        observed = {}

        def emit(study, scope, host, condition, metric, unit, stats, path):
            observed[study, condition, metric] = stats

        wake_costs(emit)
        for arm in ("before", "after"):
            rows = read_csv((HERE / "raw/notify/windows.csv").read_text())
            selected = [int(r["between"]) for r in rows if r["version"] == arm and r["speed"] == "0"]
            self.assertEqual(observed["notify", arm + "-speed-0", "between"][2], median(selected))
        for mode in ("original", "buffered"):
            events = read_csv((HERE / "raw/trace-guest/events.csv").read_text())
            gaps = defaultdict(int)
            for row in events:
                if row["mode"] == mode and row["service_ms"] == "65" and int(row["block"]) >= 0:
                    gaps[row["block"]] += bool(row["missing"])
            self.assertEqual(observed["trace-guest", mode + "-65ms", "gaps"][-1], max(gaps.values()))
        for prefix, label in (("", "original"), ("repeat-", "repeat")):
            votes = defaultdict(list)
            for row in read_csv((HERE / "raw/reader-hardware" / (prefix + "targets.csv")).read_text()):
                if row["gpu_slack_us"]:
                    votes[row["run"]].append(float(row["gpu_slack_us"]))
            stats = observed["reader-hardware", label, "gpu_slack_us"]
            self.assertEqual(stats[0], len(votes))
            self.assertEqual(stats[2], median(map(median, votes.values())))

    def test_serial_history(self):
        records = read_csv(SOURCE.read_text())
        def key(row):
            return tuple(row[name] for name in ("service_ms", "block", "arm", "seq"))

        replay = {key(r): r for r in read_csv(service_table())}
        self.assertEqual(set(replay), set(map(key, records)))
        carried = defaultdict(float)
        for row in sorted(records, key=lambda r: int(r["seq"])):
            k = key(row)
            actual = float(row["post_finish_us"])
            current = float(row["overshoot_us"])
            # Advancing the previous publication can remove at most the
            # queueing this send actually experienced.
            inherited = min(float(row["queue_us"]), carried[k[:-1]])
            carried[k[:-1]] = inherited + current
            self.assertEqual(float(replay[k]["finish_us"]), actual)
            self.assertEqual(float(replay[k]["inherited_us"]), inherited)
            self.assertEqual(float(replay[k]["fixed_finish_us"]), actual - inherited - current)

    def test_serial_inconsistent_receipts(self):
        row = read_csv(SOURCE.read_text())[0]
        for field in ("service_us", "queue_us", "post_publish_us", "actual_us"):
            with self.subTest(field=field), self.assertRaises(ValueError):
                list(replay_window([{**row, field: "nan" if field == "actual_us" else "0.25"}],
                                   int(row["service_ms"])))

    def test_repeated_windows_keep_their_pair(self):
        observed = {}

        def emit(study, scope, host, condition, metric, unit, stats, path):
            if metric == "matched":
                observed[condition] = stats

        repeat_costs(emit)
        for label, study in (("original", "notify-repeat"), ("repeat", "notify-repeat"), ("same", "notify-same")):
            values = defaultdict(dict)
            for row in read_csv((HERE / "raw" / study / "windows.csv").read_text()):
                if row["run"] == label and row["speed"] == "1":
                    values[row["launch"]][row["version"]] = int(row["matched"])
            changes = [p["after"]-p["before"] for p in values.values()]
            self.assertEqual(observed[f"after-minus-before-{label}-speed-1"][2], median(changes))

    def test_live_window_totals_and_paired_draws(self):
        observed = {}

        def emit(study, scope, host, condition, metric, unit, stats, path):
            observed[study, condition, metric] = stats

        peer_costs(emit)
        selected = [r for r in read_csv((HERE / "notify-peers/events.csv").read_text())
                    if r["source"] == "shell" and r["kind"] == "send"]
        for metric in ("main_commits", "peer_commits"):
            deltas = defaultdict(int)
            for r in selected:
                deltas[r["block"]] += int(r[metric]) * (1 if r["arm"] == "after" else -1)
            self.assertEqual(observed["notify-peers", "after-minus-before-shell-send", metric][2],
                             median(deltas.values()))

        present_costs(emit)
        votes = defaultdict(list)
        for row in read_csv((HERE / "raw/reader-present/pairs.csv").read_text()):
            votes[row["launch"]].append(float(row["rune_read_commit_us"]) - float(row["gpui_read_commit_us"]))
        self.assertAlmostEqual(observed["reader-present", "rune-minus-gpui", "read_commit"][2],
                               median(map(median, votes.values())))

    def test_process_order(self):
        for study in ("binding-cost", "binding-verified"):
            with self.subTest(study=study):
                self.check_order(study)

    def check_order(self, name):
        draws = defaultdict(list)
        for row in read_csv((HERE / "raw" / name / "samples.csv").read_text()):
            if row["warmup"] == "0":
                draws[row["mode"], row["order"], row["pair"], row["arm"]].extend(
                    int(row[key]) for key in ("first_ns", "second_ns"))
        observed = {}

        def emit(study, scope, host, condition, metric, unit, stats, path):
            if metric == "draw":
                self.assertEqual((study, scope, host, unit), (name, "test-window", "gpui", "us"))
                observed[condition] = stats

        binding_costs(emit, name)
        changes = defaultdict(list)
        for (mode, order, pair, arm), values in draws.items():
            if arm != "stock":
                continue
            other = draws[mode, order, pair, "revised"]
            change = (median(other) - median(values)) / 1000
            for group in (mode, mode + "-" + order):
                changes[group].append(change)
        self.assertTrue(changes)
        for group, values in changes.items():
            stats = observed[f"revised-minus-stock-{group}"]
            self.assertEqual(stats[0], len(values))
            self.assertAlmostEqual(stats[2], median(values))

    def test_motion_counts_by_window(self):
        observed = {}

        def emit(study, scope, host, condition, metric, unit, stats, path):
            self.assertEqual((scope, unit), ("guest", "count"))
            observed[study, host, condition, metric] = stats

        motion_costs(emit)
        for study in ("reader-motion", "reader-instant"):
            counts = defaultdict(lambda: defaultdict(int))
            for row in read_csv((HERE / "raw" / study / "samples.csv").read_text()):
                metric = "tail" if row["late_commits"] else "between"
                key = study, row["host"], "speed-" + row["speed"], metric
                counts[key][row["launch"]] += int(row["commits"])
            for key, launches in counts.items():
                values = list(launches.values())
                self.assertEqual(observed[key], (4, min(values), median(values), max(values), max(values)))
        self.assertLess(observed["reader-instant", "rune", "speed-0", "tail"][-1],
                        observed["reader-motion", "rune", "speed-0", "tail"][1])
        self.assertGreater(observed["reader-instant", "rune", "speed-1", "tail"][1], 0)

    def test_linked_commit_from_view_entry(self):
        votes = defaultdict(list)
        for row in read_csv((HERE / "raw/reader-submit/deltas.csv").read_text()):
            # Native reports use previous minus current, opposite to the archive.
            change = float(row["post_view_us"]) - float(row["post_commit_us"])
            votes[row["host"], row["launch"]].append(change)
        observed = {}

        def emit(study, scope, host, condition, metric, unit, stats, path):
            if study == "reader-submit" and condition == "candidate-minus-baseline-warm":
                observed[host, metric] = stats

        timing(emit)
        for renderer in ("gpui", "rune"):
            values = [median(group) for (host, _), group in votes.items() if host == renderer]
            stats = observed[renderer, "view_commit"]
            self.assertEqual(stats[0], len(values))
            self.assertAlmostEqual(stats[2], median(values), places=4)


if __name__ == "__main__":
    unittest.main()
