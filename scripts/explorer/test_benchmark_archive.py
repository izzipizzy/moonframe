"""Exercise the archive using the real recorded traces and an isolated extraction."""

import csv
import gzip
import hashlib
import io
import json
from pathlib import Path
import runpy
from statistics import median
import subprocess
import sys
import tempfile
import unittest
from types import MappingProxyType
from zipfile import ZipFile

from archive_replay import CHARTS
from authoring import report as files_authoring
from authoring.controls import campaign
from authoring.tabs import trial as tab_trial
from benchmark_archive import HERE, ROOT, TABLES, tables


class BenchmarkArchive(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Each assertion reads the same recordings. The extraction and
        # corruption tests still rebuild independently in fresh processes.
        cls.exports = MappingProxyType(tables())

    def test_desktop_review_requires_each_decision_and_its_matching_image(self):
        review = runpy.run_path(str(HERE / "desktop-review/replay.py"))
        for host in ("gpui", "rune"):
            record = json.loads((review["RAW"] / f"{host}.json").read_bytes())
            review["validate"](host, record)
            events = record["events"]
            without_rejection = [e for e in events if e.get("reply") != "stale 2"]
            with self.assertRaisesRegex(ValueError, "unexpected review flow"):
                review["validate"](host, dict(record, events=without_rejection))
            mismatched = [dict(e, sha256=events[-1]["sha256"]) if e.get("capture") == "applied" else e
                          for e in events]
            with self.assertRaisesRegex(ValueError, "screenshot mismatch"):
                review["validate"](host, dict(record, events=mismatched))

    def test_palette_captures_use_the_reviewed_initializer_and_original_control(self):
        raw = HERE / "raw"
        hashes = {path: digest for digest, path in (
            line.split("  ", 1) for line in (raw / "palette-lifecycle/inputs.sha256").read_text().splitlines()
        )}
        previous = raw / "mounted-review/sources.json.gz"
        self.assertEqual(hashes[previous.relative_to(ROOT).as_posix()],
                         hashlib.sha256(previous.read_bytes()).hexdigest())
        mod = "examples/cairn/mods/palette/main.luau"
        before = json.loads(gzip.decompress(previous.read_bytes()))[mod]
        after = json.loads(gzip.decompress((raw / "worker-review/sources.json.gz").read_bytes()))[mod]
        self.assertNotEqual(before, after)
        self.assertEqual(hashes["app/mods/palette/main.luau"], hashlib.sha256(after.encode()).hexdigest())
        events = (HERE / "palette-lifecycle/events.json").read_bytes()
        self.assertEqual(hashes["events.json"], hashlib.sha256(events).hexdigest())
        tap, start, reload_key, finish = json.loads(events)
        self.assertEqual(tap["type"], "tap")
        self.assertTrue(reload_key["cmd"] and reload_key["name"] == "r")
        self.assertLess(start["t"], reload_key["t"])
        self.assertLess(reload_key["t"], finish["t"])
        self.assertEqual(start["text"] + finish["text"], "session")

    def test_click_chart_uses_both_delays_and_all_blocks(self):
        rows = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        studies = ("startup-dispatch", "event-delivery", "frame-delivery", "frame-submit",
                   "input-route", "input-pacing", "input-restart")
        summary = {(r["study"], r["condition"], r["metric"]): r for r in rows
                   if r["study"] in studies}
        for study in studies:
            with (HERE / study / "summary.csv").open() as source:
                for row in csv.DictReader(source):
                    item = summary.pop((study, row["condition"], row["metric"]))
                    self.assertEqual(item["unit"], "us")
                    self.assertEqual(int(item["n"]), int(row["n"]))
                    self.assertEqual(float(item["center"]), float(row["median"]))
                    if "-minus-gpui" in row["condition"]:
                        self.assertEqual(item["host"], "paired")
        self.assertFalse(summary)

    def test_review_costs_keep_virtual_and_dense_instances_separate(self):
        rows = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        results = list(rows)
        root = HERE / "raw/review-scale"
        for study, directory in (("review-scale", root), ("review-scale-repeat", root / "repeat"),
                                 ("capture-budget", HERE / "raw/capture-budget"),
                                 ("capture-release", HERE / "raw/capture-release")):
            series = {(r["host"], r["condition"], r["metric"]): r for r in results
                      if r["study"] == study}
            with (directory / "summary.csv").open() as source:
                for row in csv.DictReader(source):
                    name = "{arm}-{layout}-{rows}x{consumers}".format(**row)
                    item = series.pop((row["renderer"], name, row["metric"]))
                    scope = "release-test-window" if study == "capture-release" else "test-window"
                    self.assertEqual(item["scope"], scope)
                    for column in ("min", "max"):
                        self.assertEqual(f"{float(item[column]):.1f}", row[column + "_us"])
                    self.assertEqual(int(item["n"]), int(row["n"]))
                    self.assertAlmostEqual(float(item["center"]), float(row["median_us"]), delta=.051)
            self.assertFalse(series)

    def test_restart_subset_contains_only_pairs_eligible_on_both_sides(self):
        with (HERE / "input-restart/routes.csv").open() as source:
            eligible = {(r["condition"], r["block"]): r for r in csv.DictReader(source)
                        if int(r["block"]) >= 0 and r["eligible"] == "1"}
        result = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        with (HERE / "input-restart/matched.csv").open() as source:
            expected = {(r["comparison"], r["metric"]) for r in csv.DictReader(source)}
        self.assertTrue(expected)
        for row in result:
            if row["study"] != "input-restart-eligible":
                continue
            left, right = row["condition"].split("-minus-")
            key = row["metric"]
            expected.remove((row["condition"], key))
            values = [float(r[key]) - float(eligible[right, b][key])
                      for (name, b), r in eligible.items() if name == left and (right, b) in eligible]
            self.assertEqual(len(values), int(row["n"]))
            self.assertEqual(median(values), float(row["center"]))
        self.assertFalse(expected)

    def test_release_tree_passes_retain_each_fixture_and_clock(self):
        path = HERE / "raw/capture-release/core.csv"
        with path.open() as source:
            costs = {}
            for row in csv.DictReader(source):
                fixture = f"{row['layout']}-{row['rows']}"
                for metric in ("debug", "guard", "clone"):
                    costs.setdefault((fixture, metric), []).append(float(row[metric + "_us"]))
        for row in csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"])):
            if row["study"] != "capture-release-split":
                continue
            self.assertEqual(row["source"], path.relative_to(ROOT).as_posix())
            self.assertEqual((row["scope"], row["unit"]), ("core", "us"))
            values = costs.pop((row["condition"], row["metric"]))
            self.assertEqual(len(values), int(row["n"]))
            self.assertEqual(median(values), float(row["center"]))
        self.assertFalse(costs)

    def test_frame_timestamps_preserve_signed_offset_on_the_same_buffer(self):
        study = HERE / "frame-delivery"
        with (study / "buffers.csv").open() as source:
            rows = list(csv.DictReader(source))
        trials = (HERE / "raw/frame-delivery/quiet.jsonl").read_text().splitlines()
        self.assertEqual(len(rows), len(trials))
        for record, line in zip(rows, trials):
            trial = json.loads(line)
            index = next(i for i, frame in enumerate(trial["frames"]) if i and frame[7])
            sample = trial["samples"][index]
            self.assertEqual(int(record["pid"]), trial["pid"])
            self.assertEqual(int(record["callback_id"]), sample[0])
            display = trial["frames"][index][0]
            self.assertEqual(int(record["first"]), display - trial["post"])
            self.assertEqual(int(record["first_callback"]), sample[7] - trial["post"])
            self.assertEqual(int(record["display_to_callback"]), sample[7] - display)
            self.assertEqual(int(record["post_to_sample"]), sample[9] - trial["post"])

    def test_metal_commit_matches_the_tag_in_the_first_changed_buffer(self):
        report = runpy.run_path(str(HERE / "frame-submit/report.py"))
        groups = dict(report["groups"]())
        for line in (HERE / "raw/frame-submit/paired.jsonl").read_text().splitlines():
            trial = json.loads(line)
            i = next(i for i, frame in enumerate(trial["frames"]) if i and frame[7])
            tag = trial["tags"][i][0]
            host = trial["arm"].split("-")[0]
            if not trial["stripe"]:
                self.assertEqual(tag, 0)
                self.assertNotIn("commit", groups[host + "-control"][trial["block"]])
                continue
            seq = (tag >> 8) & 255
            self.assertGreater(seq, 0)
            self.assertEqual(tag, (0xd3 << 16) | (seq << 8) | (255 - seq))
            commit, = [at for kind, number, at, *_ in trial["metal"]
                       if number == seq and kind == "commit"]
            actual = groups[host + "-tag"][trial["block"]]
            self.assertEqual(actual["commit"], commit - trial["post"])
            self.assertEqual(actual["commit_to_callback"], trial["samples"][i][7] - commit)

    def test_recheck_scan_includes_registration_and_source_costs(self):
        rows = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        summary = {(r["study"], r["condition"], r["metric"]): r for r in rows
                   if r["study"].startswith("catalogue-recheck-")}
        for run in ("loaded", "repeat"):
            with (HERE / "raw/catalogue-recheck" / run / "timings.csv").open() as source:
                raw = list(csv.DictReader(source))
            for arm in ("control", "scan"):
                for key in ("registration", "sources", "apply", "total"):
                    item = summary[f"catalogue-recheck-{run}", arm, key]
                    times = [int(r[key]) for r in raw if r["arm"] == arm]
                    self.assertEqual(float(item["center"]), median(times))
                    self.assertEqual(item["unit"], "ns")
                    self.assertEqual(int(item["n"]), len(times))

    def test_second_review_separates_host_and_worker_clocks(self):
        files = self.exports
        rows = csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"]))
        got = {(r["host"], r["condition"], r["metric"]): r for r in rows
               if r["study"] == "second-review"}
        with (HERE / "raw/second-review/summary.csv").open() as data:
            for expected in csv.DictReader(data):
                key = expected["renderer"], expected["app"], expected["metric"]
                item = got.pop(key)
                self.assertEqual(item["n"], expected["n"])
                divisor = 1 if expected["metric"] == "reply" else 1000
                self.assertEqual(item["unit"], "us" if divisor == 1 else "ns")
                for field, column in (("center", "median_us"), ("min", "min_us"), ("max", "max_us")):
                    self.assertAlmostEqual(float(item[field]) / divisor, float(expected[column]), delta=0.051)
        self.assertFalse(got)

    def test_live_review_uses_numbered_processes_only(self):
        files = self.exports
        rows = csv.DictReader(io.StringIO(files[TABLES / "live-review.csv"]))
        observations = {}
        for row in rows:
            path = HERE / "raw/live-review" / row["source"]
            self.assertRegex(path.name, r"^(gpui|rune)-[123]\.json$")
            trial = json.loads(path.read_bytes())["trials"][row["phase"]]
            key = row["host"], row["phase"]
            value = trial["host"]["through_check_us"]
            self.assertEqual(int(row["through_check_us"]), value)
            observations.setdefault(key, []).append(value)
        charts = csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"]))
        for row in charts:
            if row["study"] == "live-review" and row["metric"] == "through_check":
                values = observations.pop((row["host"], row["condition"]))
                self.assertEqual(int(row["n"]), len(values))
                self.assertEqual(float(row["center"]), median(values))
        self.assertFalse(observations)

    def test_cairn_distinguishes_reopening_from_preserving_input(self):
        files = self.exports
        observations = {}
        for row in csv.DictReader(io.StringIO(files[TABLES / "mounted-review.csv"])):
            path = HERE / "raw/mounted-review" / row["source"]
            self.assertRegex(path.name, r"^(gpui|rune)-[123]\.json$")
            doc = json.loads(path.read_bytes())
            self.assertEqual(doc["mode"], "scripted")
            draws = [json.loads(line.split("mounted_draw ")[1])
                     for line in doc["output"].splitlines() if line.startswith("mounted_draw ")]
            draw = draws[("Refuse", "Apply", "Undo").index(row["phase"])]
            self.assertEqual(draw["reopened"], row["phase"] != "Refuse")
            self.assertEqual(int(row["reopened"]), draw["reopened"])
            self.assertEqual(int(row["through_draw_us"]), draw["through_draw_us"])
            observations.setdefault((doc["renderer"], row["phase"]), []).append(draw["through_draw_us"])
        charts = csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"]))
        for row in charts:
            if row["study"] == "mounted-review" and row["metric"] == "through_draw":
                values = observations.pop((row["host"], row["condition"]))
                self.assertEqual(int(row["n"]), len(values))
                self.assertEqual(float(row["center"]), median(values))
        self.assertFalse(observations)

    def test_worker_draw_deltas_use_same_binary_pairs_and_keep_stale_input_separate(self):
        files = self.exports
        trials = csv.DictReader(io.StringIO(files[TABLES / "worker-review.csv"]))
        cases = {}
        for row in trials:
            host, pair, phase = row["host"], row["pair"], row["phase"]
            self.assertEqual(row["source"], f"{host}-{pair}.json")
            if phase == "Stale":
                self.assertEqual(row["arm"], "worker")
            if row["metric"] == "draw":
                cases.setdefault((host, phase, pair), {})[row["arm"]] = int(row["us"])
        for host in ("gpui", "rune"):
            for pair in ("1", "2", "3"):
                self.assertEqual(set(cases.pop((host, "Stale", pair))), {"worker"})
        for row in csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"])):
            prefix = "worker-minus-mounted-"
            if row["study"] != "worker-review" or not row["condition"].startswith(prefix):
                continue
            self.assertEqual((row["unit"], row["metric"]), ("us", "draw"))
            phase = row["condition"].removeprefix(prefix)
            draws = [cases.pop((row["host"], phase, pair)) for pair in ("1", "2", "3")]
            self.assertEqual(float(row["center"]), median(d["worker"] - d["mounted"] for d in draws))
        self.assertFalse(cases)

    def test_reload_owner_and_total_use_matching_pairs(self):
        rows = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        summary = {(r["study"], r["metric"]): r for r in rows
                   if r["condition"] == "worker-minus-inline"}
        folder = HERE / "raw/catalogue-watch"
        self.assertTrue((folder / "release.csv").exists())
        for path in folder.glob("*.csv"):
            with path.open() as file:
                blocks = {}
                for record in csv.DictReader(file):
                    blocks.setdefault(record["pair"], {})[record["worker"]] = record
            for metric in ("apply", "total"):
                delta = [int(b["true"][metric]) - int(b["false"][metric])
                         for b in blocks.values()]
                row = summary["catalogue-watch-" + path.stem, metric]
                self.assertEqual(float(row["center"]), median(delta))
                self.assertEqual(row["unit"], "ns")

    def test_launch_peak_is_process_high_water_and_pairs_preserve_units(self):
        rows = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        summary = {(r["condition"], r["metric"]): r for r in rows if r["study"] == "launch-memory"}
        blocks = {}
        for line in (HERE / "raw/launch-memory/launch.jsonl").read_text().splitlines():
            r = json.loads(line)
            blocks.setdefault(r["block"], {})[r["arm"]] = r["exit"][2]
        for host in ("gpui", "rune"):
            arm = host + "-parallel"
            delta = [b[arm] - b[host] for b in blocks.values()]
            row = summary[arm + "-minus-" + host, "peak_rss"]
            self.assertEqual(float(row["center"]), median(delta))
            self.assertEqual(int(row["n"]), len(delta))
            self.assertEqual(row["unit"], "bytes")
            self.assertEqual(summary[arm, "launch_samples"]["unit"], "count")
            self.assertEqual(summary[arm, "first"]["unit"], "us")

    def test_catalogue_reports_first_load_and_repeat_separately(self):
        exported = self.exports[TABLES / "comparisons.csv"]
        summary = {(r["study"], r["condition"], r["metric"]): r
                   for r in csv.DictReader(io.StringIO(exported))}
        folder = HERE / "raw/catalogue-cost"
        with (folder / "phases.csv").open() as file:
            rows = list(csv.DictReader(file))
        for condition, field in (("open", "compile"), ("reload", "compile2")):
            row = summary["catalogue-phases", condition, "compile"]
            self.assertEqual(float(row["center"]), median(int(r[field]) for r in rows))
            self.assertEqual(row["unit"], "ns")
        for series, arm in (("transfer", "candidate"), ("matched", "after"), ("repeat", "after")):
            with (folder / f"{series}.csv").open() as file:
                blocks = {}
                for r in csv.DictReader(file):
                    blocks.setdefault(r["pair"], {})[r["arm"]] = r
            for metric in ("open", "catalogue", "reload", "repeat", "gallery"):
                delta = [int(b[arm][metric]) - int(b["before"][metric])
                         for b in blocks.values()]
                row = summary[f"catalogue-{series}", f"{arm}-minus-before", metric]
                self.assertEqual(int(row["n"]), len(delta))
                self.assertEqual(float(row["center"]), median(delta))

    def test_first_click_pairs_use_the_same_binary_and_two_distinct_endpoints(self):
        exported = self.exports[TABLES / "comparisons.csv"]
        summary = {(r["study"], r["condition"], r["metric"]): r
                   for r in csv.DictReader(io.StringIO(exported))}
        for series in ("now", "later"):
            path = HERE / f"raw/first-click/{series}.jsonl"
            rows = [json.loads(line) for line in path.read_text().splitlines()]
            changes = {"first": [], "threshold": []}
            for start in range(0, len(rows), 5):
                block = {r["arm"]: r for r in rows[start:start + 5]}
                self.assertEqual(block["instant"]["sha256"], block["control"]["sha256"])
                for metric, reached in (
                    ("first", lambda f: f[7] > 0),
                    ("threshold", lambda f: f[2] <= 90 and f[3] >= 200 and f[6] <= 90),
                ):
                    def latency(r):
                        return next(f[0] for f in r["frames"][1:] if reached(f)) - r["post"]

                    changes[metric].append(latency(block["instant"]) - latency(block["control"]))
            for metric, values in changes.items():
                row = summary["first-click-" + series, "instant-minus-control", metric]
                self.assertEqual(int(row["n"]), len(values))
                self.assertEqual(float(row["center"]), median(values))
                self.assertEqual(row["unit"], "us")

    def test_instant_rows_keep_sibling_and_child_motion(self):
        data = json.loads((HERE / "raw/live/rune-row-fills.json").read_text())
        self.assertEqual(data["rows"], ["none", "zero", "default", "child"])
        self.assertEqual(data["step_hz"], 120)
        green = [0, 255, 0, 255]
        before, after = data["before"], data["after"]
        self.assertEqual(before[0], [[255, 0, 255, 255]] * 4)
        self.assertEqual(after[0], before[0])
        self.assertEqual(before[-1], [green] * 4)
        self.assertEqual(len(before), data["step_hz"] + 1)
        for old, new in zip(before[1:], after[1:], strict=True):
            self.assertEqual(old, [old[0]] * 4)
            self.assertEqual(new[:2], [green, green])
            self.assertEqual(new[2:], old[2:])
        threshold = next(i for i, ((r, g, b, _), *_) in enumerate(before)
                         if g >= 200 and max(r, b) <= 90)
        self.assertEqual(threshold, 24)
        self.assertEqual(next(i for i, row in enumerate(before) if row[0] == green), 53)

    def test_startup_deltas_use_pairs_and_split_the_posted_click(self):
        # Each block contains both Rune modes. The order varies across blocks.
        exported = self.exports[TABLES / "comparisons.csv"]
        summary = {(r["study"], r["host"], r["condition"], r["metric"]): r
                   for r in csv.DictReader(io.StringIO(exported))}
        folder = HERE / "raw/startup-phases"
        for trial, metric in (("launch", "marker"), ("input", "post_to_change")):
            study = "startup-" + trial
            samples = [json.loads(line) for line in (folder / (trial + ".jsonl")).read_text().splitlines()]
            deltas, residuals = [], []
            for i in range(0, len(samples), 3):
                values = {}
                for r in samples[i:i + 3]:
                    if trial == "launch":
                        values[r["arm"]] = r["marker"][0] - r["start"][0]
                    else:
                        post, green = r["response"]
                        values[r["arm"]] = green - post
                        if r["arm"] == "defer":
                            events = iter(r["marks"])
                            next(t for t, step, host in events if (step, host) == ("settled", "shell"))
                            next(t for t, step, host in events if (step, host) == ("built", "rune"))
                            submit = next(t for t, step, host in events if (step, host) == ("submitted", "rune"))
                            elapsed = submit - r["start"][1]
                            residuals.append(green - r["start"][0] - elapsed)
                deltas.append(values["defer"] - values["rune"])
            row = summary[study, "rune", "defer-minus-rune", metric]
            self.assertEqual(float(row["center"]), median(deltas))
            self.assertEqual(int(row["n"]), len(deltas))
            if trial == "input":
                row = summary[study, "rune", "defer", "next_submit_to_change"]
                self.assertEqual(float(row["center"]), median(residuals))
                self.assertNotIn((study, "gpui", "baseline", "next_submit_to_change"), summary)

    def test_clipped_guard_agrees_across_renderers(self):
        folder = HERE / "raw/live"
        baseline = json.loads((folder / "guard-visibility-gpui.json").read_text())
        gpui = json.loads((folder / "guard-visibility-gpui-sized.json").read_text())
        rune = json.loads((folder / "guard-visibility-rune.json").read_text())
        for field in ("viewport", "scale"):
            self.assertEqual(gpui[field], rune[field])
        gap = gpui["before_renderer_commit"]
        self.assertEqual(gap["result"], "stale")
        self.assertEqual(gap["accesskit"], gpui["blocked"]["accesskit"])
        self.assertNotEqual(gap["recorded"], gap["current"])
        for state, stamp in (("blocked", "recorded"), ("ready", "current")):
            draw = gpui[state]
            self.assertLess(baseline[state]["rect"][2], draw["rect"][2])
            self.assertEqual(baseline[state]["ancestor_clipped_rect"], draw["ancestor_clipped_rect"])
            for field in ("owner", "action", "id", "rect", "parent_rect", "ancestor_clipped_rect",
                          "inside", "declaration", "ungranted_unknown", "permitted_unknown"):
                self.assertEqual(draw[field], rune[state][field])
            self.assertEqual(draw["revision"], gap[stamp])
            self.assertEqual(draw["argument"], dict(rune[state]["argument"], revision=gap[stamp]))
            self.assertEqual(draw["paint"]["clipped_extent"], draw["ancestor_clipped_rect"])
            guarded, other = (draw["accesskit"][k] for k in ("guarded", "other"))
            self.assertEqual(guarded["label"], other["label"])
            self.assertNotEqual(guarded["accesskit_id"], other["accesskit_id"])
            self.assertTrue(other["click"])
            self.assertEqual(guarded["click"], rune[state]["accesskit"]["click"])
        self.assertEqual(gpui["after_inspection"], {"blocked_outside": 0, "blocked_inside": 0,
                                                   "ready_outside": 0, "ready_inside": 1})

    def test_guard_revision_and_accessibility_share_a_clipped_draw(self):
        record = json.loads((HERE / "raw/live/guard-visibility-rune.json").read_text())
        transition = record["before_renderer_commit"]
        self.assertEqual(transition["result"], "stale")
        self.assertTrue(transition["accesskit_disabled"])
        self.assertNotEqual(transition["recorded"], transition["current"])
        self.assertEqual(record["blocked"]["key"], record["ready"]["key"])
        for state, stamp, allowed in (("blocked", "recorded", False), ("ready", "current", True)):
            draw = record[state]
            self.assertEqual(draw["revision"], transition[stamp])
            self.assertEqual(draw["argument"]["revision"], draw["revision"])
            self.assertIs(draw["argument"]["value"], allowed)
            self.assertIs(draw["declaration"]["enabled"], allowed)
            self.assertIn("availability_inputs", draw["ungranted_unknown"])
            self.assertIn("presentation", draw["permitted_unknown"])
            node = draw["accesskit"]
            self.assertEqual(node["author_id"], draw["key"])
            self.assertIs(node["disabled"], not allowed)
            self.assertIs(node["click"], allowed)
            self.assertEqual(node["bounds"], draw["rect"])
            left, _, width, _ = draw["ancestor_clipped_rect"]
            self.assertLess(draw["inside"][0], left + width)
            self.assertGreater(draw["clipped_out"][0], left + width)
            self.assertLess(draw["clipped_out"][0], draw["rect"][0] + draw["rect"][2])
            self.assertTrue(draw["contains_inside"])
            self.assertFalse(draw["contains_clipped_out"])
            glyphs = draw["paint"]["glyphs"]
            edges = [(g["center"][0], min(c[2] for c in [g["clip"], *g["outer_clips"]]))
                     for g in glyphs]
            self.assertTrue(any(x < right == left + width for x, right in edges))
            self.assertTrue(any(x > right == left + width for x, right in edges))
        self.assertEqual(record["after_inspection"],
                         {"blocked_click": False, "ready_click": True, "one_received": True})

    def test_intent_client_follows_the_public_mapping_and_requires_a_current_load(self):
        record = json.loads((HERE / "raw/authoring/intent-v1.json").read_text())
        folder = HERE / "authoring/intent"
        for name in ("client.py", "describe.json", "task.md"):
            digest = hashlib.sha256((folder / name).read_bytes()).hexdigest()
            self.assertEqual(digest, record["author_files"][name])
        runs = record["runs"]
        self.assertEqual(set(runs), {"mapped", "reversed", "redacted", "advanced"})
        self.assertEqual(runs["mapped"]["exchanges"][0]["reply"],
                         json.loads((folder / "describe.json").read_text()))
        for case, run in runs.items():
            self.assertEqual(run["exit"], 0)
            wire = run["exchanges"]
            self.assertLessEqual(len(wire), 12)
            for private in ("Queue task", "Schedule job", "Launch build", "Private project"):
                self.assertNotIn(private, json.dumps(wire))
            answer = run["evidence"]
            self.assertIs(answer["requested"], case != "redacted")
            self.assertIs(answer["verified"], case in ("mapped", "reversed"))
            calls = {item["request"]["method"]: item for item in wire}
            self.assertEqual(len(calls), len(wire))
            offer = calls["describe"]["reply"]["edit_site"]
            if case == "redacted":
                self.assertNotIn("intents", offer)
                self.assertEqual(set(calls), {"describe"})
                continue
            pick = calls["picked"]["reply"]
            target = {"owner": pick["owner"], "id": pick["item"]["id"],
                      "action": pick["item"]["action"]}
            proposal = calls["propose_site"]
            key = "c9" if case == "reversed" else "c1"
            self.assertEqual(proposal["request"], dict(target, method="propose_site",
                                                      change=key, revision=pick["revision"]))
            intent = offer["intents"][key]
            self.assertEqual(intent, "Describe submission for a later time")
            ack = proposal["reply"]
            self.assertTrue(ack["proposed"])
            self.assertEqual(ack["revision"], pick["revision"])
            receipt = {"proposal": ack["proposal"], "revision": pick["revision"]}
            self.assertEqual(calls["outcome"]["request"], dict(receipt, method="outcome"))
            result = calls["outcome"]["reply"]
            if case == "advanced":
                self.assertEqual(result, {"error": {"code": "stale"}})
                continue
            self.assertEqual(result["state"], "loaded")
            self.assertTrue(result["written"])
            for field, value in receipt.items():
                self.assertEqual(result[field], value)
            self.assertEqual(result["confirmation"], {"site": offer["site"], "change": key,
                                                      "intent": intent})
            self.assertEqual(calls["query"]["request"], dict(target, method="query"))
            current = calls["query"]["reply"]
            self.assertEqual(current["owner"], target["owner"])
            self.assertEqual(current["revision"], result["loaded_revision"])
            self.assertNotEqual(current["revision"], pick["revision"])
            self.assertFalse(current["item"]["ambiguous"])
            for field in ("action", "id"):
                self.assertEqual(current["item"][field], target[field])
            self.assertEqual(result["draw"], "unobserved")
            self.assertEqual(result["presentation"], "unsupported")

    def test_frozen_client_stops_on_missing_field_then_verifies_both_loads(self):
        source = (HERE / "authoring/client/client.py").read_bytes()
        for attempt in ("first", "retry"):
            record = json.loads((HERE / f"raw/authoring/client-{attempt}.json").read_text())
            self.assertEqual(record["client_sha256"], hashlib.sha256(source).hexdigest())
            apply, undo = record["sessions"]
            self.assertEqual([apply["phase"], undo["phase"]], ["apply", "undo"])
            offer = undo["exchanges"][0]["reply"]["edit_site"]
            if attempt == "first":
                self.assertNotIn("field", offer)
                self.assertFalse(undo["evidence"]["requested"])
                self.assertEqual(len(undo["exchanges"]), 1)
                self.assertNotEqual(record["host_result"], 0)
            else:
                self.assertEqual(offer["field"], "label")
                self.assertEqual(record["host_result"], 0)
            for session in ([apply] if attempt == "first" else [apply, undo]):
                wire = session["exchanges"]
                self.assertLessEqual(len(wire), 12)
                for private in ("Queue task", "Schedule job"):
                    self.assertNotIn(private, json.dumps(wire))
                replies = {r["request"]["method"]: r["reply"] for r in wire}
                receipt = replies["outcome"]
                self.assertEqual(receipt["state"], "loaded")
                self.assertEqual(receipt["revision"], replies["picked"]["revision"])
                self.assertEqual(receipt["loaded_revision"], replies["query"]["revision"])
                self.assertEqual(receipt["draw"], "unobserved")
                self.assertEqual(receipt["presentation"], "unsupported")
                self.assertFalse(session["evidence"]["label_verified"])

    def test_control_owners_replay_without_the_checkout(self):
        report = json.loads(campaign.RAW.read_text())
        campaign.check(report)
        # A retained checked ID must survive a visual reorder.
        result = report["authors"][0]["tasks"]["grid"]["cases"][0]
        result["draws"][7]["state"]["checked"] = {"one": True}
        with self.assertRaisesRegex(ValueError, "state at step 7"):
            campaign.check(report)

    def test_review_outcomes_match_the_picked_and_reloaded_revisions(self):
        for host, study in (("gpui", "outcomes"), ("rune", "outcomes"),
                            ("gpui", "replay"), ("rune", "replay")):
            lines = (HERE / f"raw/live/review-{study}-{host}.txt").read_text().splitlines()
            records = [json.loads(line.split("journey-wire ", 1)[1])
                       for line in lines if "journey-wire " in line]
            proposals = {}
            outcomes = {}
            for record in records:
                request, reply = record["request"], record["reply"]
                method = request["method"]
                if method in ("propose_prefix", "propose_prefix_undo"):
                    self.assertTrue(reply["proposed"])
                    self.assertEqual(reply["revision"], request["revision"])
                    proposal = reply["proposal"]
                    self.assertNotIn(proposal, proposals)
                    proposals[proposal] = request
                    outcomes[proposal] = []
                elif method == "outcome":
                    proposal = request["proposal"]
                    self.assertEqual(request["revision"], proposals[proposal]["revision"])
                    self.assertEqual(reply["proposal"], proposal)
                    self.assertEqual(reply["revision"], request["revision"])
                    self.assertEqual(reply["presentation"], "unsupported")
                    self.assertEqual(reply["written"], reply["state"] != "queued")
                    outcomes[proposal].append(reply)
            completed = set()
            for proposal, sequence in outcomes.items():
                if len(sequence) == 1:  # Rune additionally ran the first-frame pick alone.
                    self.assertEqual(sequence[0]["state"], "queued")
                    continue
                # The second campaign reads again while the worker owns the snapshot.
                queued = [("queued", "unobserved")] * (2 if study == "replay" else 1)
                self.assertEqual([(r["state"], r["draw"]) for r in sequence], queued + [
                    ("written", "unobserved"),
                    ("loaded", "unobserved"), ("loaded", "observed")])
                loaded = sequence[-1]["loaded_revision"]
                self.assertTrue(loaded and loaded != proposals[proposal]["revision"])
                self.assertEqual(sequence[-2]["loaded_revision"], loaded)
                queries = [r["reply"] for r in records if r["request"]["method"] == "query"
                           and r["reply"]["revision"] == loaded]
                self.assertTrue(queries)
                for live in queries:
                    self.assertEqual(live["owner"], proposals[proposal]["owner"])
                    self.assertTrue(live["item"]["disabled"])
                    for key in ("action", "id"):
                        self.assertEqual(live["item"][key], proposals[proposal][key])
                completed.add(proposals[proposal]["method"])
            self.assertEqual(completed, {"propose_prefix", "propose_prefix_undo"})
            for private in ("Save first", "Needs sync", "Run B", ".luau"):
                self.assertNotIn(private, json.dumps(records))

    def test_tab_submissions_kept_the_guard_after_reordering(self):
        raw = (HERE / "raw/authoring/tabs-attempts-v1.json").read_text()
        attempts = json.loads(raw)["attempts"]
        for arm in ("ordinary", "declarative"):
            attempt = attempts[arm]
            self.assertEqual(tab_trial.starter(arm), attempt["starter"])
            for field in ("starter", "submission"):
                source = attempt[field].encode()
                self.assertEqual(hashlib.sha256(source).hexdigest(), attempt[field + "_sha256"])
            self.assertTrue(attempt["passed"])
            self.assertFalse(attempt["diagnostics"])
            result = attempt["runtime"]
            self.assertEqual(result["stale_invoke"], "stale")
            self.assertEqual(result["remaining_selected"], "api")
            for case in ("pinned", "unpinned"):
                public = result[case]["public"]
                self.assertEqual(public["observed"]["disabled"], case == "pinned")
                self.assertIn("availability_inputs", public["unknown"])

    def test_inbox_peer_invalidates_both_decisions_before_fresh_review(self):
        for host in ("gpui", "rune"):
            rows = (HERE / f"raw/live/inbox-peer-{host}-v1.txt").read_text().splitlines()
            for arm in files_authoring.ARMS:
                events = [r.split(",") for r in rows if f",{arm}," in r]
                self.assertEqual([r[2:] for r in events if r[0] == "inbox_stale"], [
                    ["Apply", "picked=left", "peer_changed=true"],
                    ["Undo", "picked=right", "peer_changed=true"],
                ])
                frames = [r for r in events if r[0] == "inbox_native" and r[4] == "first"]
                self.assertEqual([r[3] for r in frames], ["Applied", "Undone"])
                self.assertIn('"Unsent draft"', frames[0][6])
                self.assertIn('"Draft: Newer left"', frames[1][6])

    def test_inspection_delta_pairs_the_same_keystroke(self):
        exported = self.exports[TABLES / "comparisons.csv"]
        rows = {r["host"]: r for r in csv.DictReader(io.StringIO(exported))
                if r["study"] == "palette-inspection" and r["condition"] == "picking-minus-off"}
        for host in ("gpui", "rune"):
            pairs = {}
            with (ROOT / rows[host]["source"]).open() as source:
                for r in csv.DictReader(source):
                    if int(r["pair"]) >= 2 and r["event"] != "idle":
                        key = r["pair"], r["cycle"], r["event"]
                        pairs.setdefault(key, {})[r["armed"]] = int(r["ns"])
            deltas = [p["true"] - p["false"] for p in pairs.values()]
            self.assertEqual(len(deltas), int(rows[host]["n"]))
            self.assertEqual(median(deltas), float(rows[host]["center"]))

    def test_picked_proposals_follow_the_same_protocol_on_both_hosts(self):
        raw = (HERE / "raw/live/journey-protocol.jsonl").read_text()
        rows = [json.loads(line) for line in raw.splitlines()]
        transcripts = {}
        for host in ("gpui", "rune"):
            revisions = set()
            transcript = []
            for undo in (False, True):
                session = [row for row in rows if row["host"] == host and row["undo"] is undo]
                schema, status, pick, explanation, offer = [r["reply"] for r in session]
                key = explanation["declared"]["reason_display"]["key"]
                method = schema[key]["method"]
                self.assertEqual(schema[key]["mode"], "undo" if undo else "apply")
                self.assertEqual([r["request"]["method"] for r in session],
                                 ["describe", "status", "picked", "explain", method])
                revision = status["revision"]
                self.assertTrue(revision and status["current"] and pick["item"]["disabled"])
                self.assertNotIn(revision, revisions)
                revisions.add(revision)
                self.assertEqual(pick["revision"], revision)
                for request in (session[3]["request"], session[4]["request"]):
                    self.assertEqual(request["revision"], revision)
                    self.assertEqual(request["owner"], pick["owner"])
                    for field in ("action", "id"):
                        self.assertEqual(request[field], pick["item"][field])
                self.assertEqual(offer, {"proposed": True})
                payload = [[r["request"], r["reply"]] for r in session]
                transcript.append(json.dumps(payload, sort_keys=True).replace(revision, "<draw>"))
            transcripts[host] = transcript
        self.assertEqual(transcripts["gpui"], transcripts["rune"])
        for text in ("Save first", "Needs sync", "Run B", "Hors ligne", ".luau"):
            self.assertNotIn(text, raw)

    def test_width_decisions_and_rediscovered_inbox_owners_survive_integration(self):
        for host in ("GPUI", "Rune"):
            lines = (HERE / f"raw/live/scope-{host.lower()}-v1.log").read_text().splitlines()
            bands = [line.split(",") for line in lines if line.startswith("width-band,")]
            self.assertEqual({row[3] for row in bands}, {"true", "false"})
            for _, _, _, changed, first, settled, previous, current in bands:
                self.assertEqual(first, settled)
                self.assertEqual(first, "2" if changed == "true" else "1")
                self.assertEqual(previous != current, changed == "true")
            for arm in files_authoring.ARMS:
                prefix = f"inbox_native,{host},{arm},"
                edits = [line.split(",", 6) for line in lines if line.startswith(prefix)]
                firsts = {row[3]: json.JSONDecoder().raw_decode(row[6])[0]
                          for row in edits if row[4] == "first"}
                for phase, left, right in (("Applied", "Unsent draft", "Unsent draft"),
                                           ("Undone", "Draft: Newer left", "Draft: Private right")):
                    self.assertEqual(firsts[phase], [[left, "You: On my way"], ["Bring lunch", right]])

    def test_first_and_settled_labels_follow_their_width_contracts(self):
        requests = [239, 240, 241, 239, 241]
        for host in ("gpui", "rune"):
            path = HERE / f"raw/live/joined-final-{host}-v1.log"
            frames = [line.split(",") for line in path.read_text().splitlines()
                      if line.startswith("files-frame,")]
            for phase in ("first", "settled"):
                rows = [row for row in frames if row[2] == phase]
                self.assertEqual([int(row[3]) for row in rows], requests * 2)
                measured = [241, *requests[:-1]] if phase == "first" else requests
                self.assertEqual([row[-1] for row in rows],
                                 [str(w >= 240).lower() for w in requests + measured])

    def test_shared_inbox_draws_match_the_submissions_and_preserve_newer_input(self):
        base = (HERE / "authoring/inbox-starter.luau").read_bytes()
        record = json.loads((HERE / "raw/authoring/inbox-attempts-v1.json").read_text())
        self.assertEqual(hashlib.sha256(base).hexdigest(), record["base_sha256"])
        self.assertEqual(record["ordinary"]["starter_sha256"], record["base_sha256"])
        for arm in files_authoring.ARMS:
            self.assertNotEqual(record[arm]["starter_sha256"], record[arm]["candidate_sha256"])
            for host in ("GPUI", "Rune"):
                path = HERE / f"raw/live/inbox-native-{host.lower()}-v1.log"
                frames = [line.split(",", 6) for line in path.read_text().splitlines()
                          if line.startswith(f"inbox_native,{host},{arm},")]
                self.assertEqual([(f[3], f[4]) for f in frames], [
                    ("Initial", "settled"), ("Applied", "first"), ("Applied", "settled"),
                    ("Newer", "settled"), ("Undone", "first"), ("Undone", "settled"),
                ])
                for frame in frames:
                    left, right = json.JSONDecoder().raw_decode(frame[6])[0]
                    self.assertEqual((left[1], right[0]), ("You: On my way", "Bring lunch"))
                    if frame[3] in ("Applied", "Newer"):
                        self.assertEqual((left[0], right[1]), ("Unsent draft", "Unsent draft"))
                    else:
                        text = "Private left" if frame[3] == "Initial" else "Newer left"
                        self.assertEqual((left[0], right[1]), (f"Draft: {text}", "Draft: Private right"))

    def test_independent_edits_reached_both_hosts_and_undo_kept_newer_input(self):
        folder = HERE / "raw/authoring"
        record = json.loads((folder / "files-attempts-v1.json").read_text())

        def samples(host, kind, arm, run):
            with (folder / f"files-{host}-{kind}-v1.csv").open() as data:
                return [r for r in csv.DictReader(data) if (r["arm"], r["run"]) == (arm, run)]

        for arm in files_authoring.ARMS:
            self.assertEqual(record["attempts"][arm]["result"]["behavior"], "pass")
            for run in ("A", "B"):
                gpui = samples("gpui", "frames", arm, run)
                rune = samples("rune", "frames", arm, run)
                self.assertEqual(gpui[0]["phase"], "unscrolled")
                self.assertEqual([r["size_present"] for r in gpui[1:]], [r["active"] for r in rune])
                for host in ("gpui", "rune"):
                    times = samples(host, "times", arm, run)
                    self.assertEqual([r["phase"] for r in times], ["apply", "undo"])
                for t in samples("gpui", "times", arm, run):
                    first = next(r for r in gpui if r["phase"] == t["phase"])
                    self.assertEqual(int(first["frame"]), int(t["before"]) + 1)
                for r in gpui:
                    if r["phase"] in ("newer", "undo"):
                        self.assertEqual(r["cursor"], "2")
                        self.assertEqual(float(gpui[0]["name_y_pt"]) - float(r["name_y_pt"]), 16)
                for r in rune:
                    if r["phase"] in ("newer", "undo-first", "undo-settled"):
                        self.assertEqual((r["cursor_on_main"], r["scroll_y_pt"]), ("true", "16"))
                    if r["phase"].endswith("-settled"):
                        self.assertEqual(r["exiting"], "false")
                        visible = r["phase"] == "undo-settled" or float(r["requested_pt"]) >= 240
                        self.assertEqual(r["active"], str(visible).lower())

    def test_files_pairs_match_the_standalone_report(self):
        record = json.loads((HERE / "raw/authoring/files-size-v1.json").read_text())
        report = files_authoring.summary(record)
        exported = self.exports[TABLES / "comparisons.csv"]
        rows = {(r["metric"], r["condition"]): r for r in csv.DictReader(io.StringIO(exported))
                if r["study"] == "files-controls"}
        for metric, key in (("reload", "reload_us"), ("width_messages_total", "width_sequence_us")):
            for arm in files_authoring.ARMS:
                row = rows[metric, arm]
                self.assertEqual(int(row["n"]), report["pairs"])
                self.assertEqual(float(row["center"]) / 1000, report[key][arm]["median"])
                self.assertEqual(float(row["p95"]) / 1000, report[key][arm]["p95"])
            delta = rows[metric, "declarative-minus-ordinary"]
            self.assertEqual(float(delta["center"]) / 1000, report[key]["paired_median_delta"])

    def test_peer_deltas_match_block_host_and_warm_click(self):
        files = self.exports
        clicks = list(csv.DictReader(io.StringIO(files[TABLES / "desktop-peer.csv"])))
        self.assertEqual(len(clicks), 48)
        charts = csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"]))
        deltas = {(r["host"], r["metric"]): r for r in charts
                  if r["study"] == "desktop-peer" and r["condition"] == "blocked-minus-done"}
        for host in ("gpui", "rune"):
            for metric in ("first", "near"):
                values = {(r["block"], r["click"], r["arm"]): int(r[metric + "_us"])
                          for r in clicks if r["host"] == host}
                paired = [values[block, str(i), "blocked"] - values[block, str(i), "done"]
                          for block in ("0", "1") for i in range(2, 7)]
                row = deltas[host, metric]
                self.assertEqual(int(row["n"]), len(paired))
                self.assertEqual(float(row["center"]), median(paired))
                self.assertEqual(int(row["max"]), max(paired))

    def test_worker_timings_and_process_memory_use_distinct_populations(self):
        raw = HERE / "raw/replay-stages"
        records = csv.DictReader(io.StringIO(self.exports[TABLES / "comparisons.csv"]))
        rows = {(r["condition"], r["metric"]): r for r in records if r["study"] == "replay-stages"}
        summaries = csv.DictReader(io.StringIO((raw / "summary.csv").read_text()))
        for item in summaries:
            actual = rows[item["arm"] + "-dense-96-4", item["metric"]]
            self.assertEqual(actual["unit"], "us")
            self.assertEqual(actual["n"], item["n"])
            for key, field in (("min", "min_us"), ("center", "median_us"), ("max", "max_us")):
                self.assertEqual(float(actual[key]), float(item[field]))
        processes = list(csv.DictReader(io.StringIO((raw / "processes.csv").read_text())))
        for condition in {r["arm"] + "-" + r["case"] for r in processes}:
            subset = [r for r in processes if r["arm"] + "-" + r["case"] == condition]
            rss = rows[condition, "max_rss"]
            self.assertEqual(int(rss["n"]), len(subset))
            self.assertEqual(float(rss["center"]), median(int(r["max_rss_bytes"]) for r in subset))
            self.assertEqual(int(rows[condition, "reply"]["n"]), 3 * len(subset))
            self.assertEqual(int(rows[condition, "bytecode_misses"]["n"]), len(subset))
            self.assertEqual(int(rows[condition, "draw_read"]["n"]), 3 * len(subset))

    def test_all_distributions_have_sources_and_consistent_order_statistics(self):
        files = self.exports
        seen = set()
        for row in csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"])):
            key = tuple(row[k] for k in ("study", "scope", "host", "condition", "metric"))
            self.assertNotIn(key, seen)
            seen.add(key)
            self.assertTrue((ROOT / row["source"]).is_file(), key)
            self.assertIn(row["unit"], ("ms", "us", "ns", "count", "bytes"))
            self.assertGreater(int(row["n"]), 0, key)
            stats = [float(row[k]) for k in ("min", "center", "p95", "max")]
            self.assertEqual(stats, sorted(stats), key)

    def test_round_trip_and_detect_changed_recording(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            tool = (HERE / "benchmark_archive.py").relative_to(ROOT)
            cmd = [sys.executable, "-B", str(tool)]
            archive = dest / "snapshot.zip"
            subprocess.run([*cmd, "--bundle", archive], cwd=ROOT, check=True, capture_output=True)
            with ZipFile(archive) as snap:
                snap.extractall(dest)
                for line in snap.read("SHA256SUMS").decode().splitlines():
                    expected, name = line.split("  ", 1)
                    self.assertEqual(hashlib.sha256((dest / name).read_bytes()).hexdigest(), expected)
            replay = subprocess.run([*cmd, "--replay"], cwd=dest, capture_output=True, text=True)
            self.assertEqual(replay.returncode, 0, replay.stderr)
            self.assertIn("Replayed", replay.stdout)
            kit = dest / HERE.relative_to(ROOT)
            hook = "event-delivery/Receipt.m"
            self.assertEqual((kit / hook).read_bytes(), (HERE / hook).read_bytes())
            # An extracted kit must reject edits to the measurement code
            # even when every recorded CSV, figure and trace is intact.
            source = kit / hook
            source.write_bytes(source.read_bytes() + b"\n")
            changed = subprocess.run([*cmd, "--replay"], cwd=dest, capture_output=True, text=True)
            self.assertNotEqual(changed.returncode, 0)
            self.assertIn(f"changed file scripts/explorer/{hook}", changed.stderr)
            source.write_bytes((HERE / hook).read_bytes())
            manifest = (kit / "tables/evidence.sha256").read_text().splitlines()
            for name in (
                "first-click/timeline.svg",
                "figures/first-click-2026-12-16.png",
                "figures/tabs-pinned.png",
                "figures/tabs-reordered.png",
                "figures/tabs-events.json",
                *(f"figures/{chart}.{ext}" for chart in CHARTS for ext in ("png", "svg")),
                "figures/palette-closed.png",
                "figures/palette-kept.png",
            ):
                original = HERE / name
                sha = hashlib.sha256(original.read_bytes()).hexdigest()
                self.assertIn(f"{sha}  {original.relative_to(ROOT).as_posix()}", manifest)
                self.assertEqual((kit / name).read_bytes(), original.read_bytes())
            original = archive.read_bytes()
            retry = subprocess.run([*cmd, "--bundle", archive], cwd=dest, capture_output=True)
            self.assertNotEqual(retry.returncode, 0)
            self.assertEqual(original, archive.read_bytes())

            comparisons = kit / "tables/comparisons.csv"
            recorded = comparisons.read_bytes()
            comparisons.write_bytes(recorded.replace(b"palette-inspection,", b"lost-study,", 1))
            reject = subprocess.run([*cmd, "--write"], cwd=dest, capture_output=True, text=True)
            self.assertNotEqual(reject.returncode, 0)
            self.assertIn("comparisons.csv: lost-study,", reject.stderr)
            comparisons.write_bytes(recorded)

            evidence = dest / "scripts/explorer/raw/live/shell-reload-pilot.csv"
            evidence.write_bytes(evidence.read_bytes() + b"\n")
            for extra in ([], ["--write"]):
                result = subprocess.run([*cmd, *extra], cwd=dest, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("evidence", result.stderr)


if __name__ == "__main__":
    unittest.main()
