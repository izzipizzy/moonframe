"""Build distributions from paired dispatches, host reviews and isolated tree passes."""
from collections import defaultdict
import csv
import json
from io import StringIO
from math import ceil, isfinite
from pathlib import Path
import runpy
from statistics import median

HERE = Path(__file__).resolve().parent


def read_csv(text):
    return list(csv.DictReader(StringIO(text)))


def distribution(values, expected, *, nearest=False, signed=False):
    ordered = sorted(values)
    if len(ordered) != expected or (not signed and min(ordered) < 0):
        raise ValueError(f"expected {expected} valid samples, got {len(ordered)}")
    middle = ordered[ceil(expected / 2) - 1] if nearest else median(ordered)
    return expected, ordered[0], middle, ordered[ceil(.95 * expected) - 1], ordered[-1]


def dispatch_costs(emit, study, blocks, source="summary.csv"):
    report = runpy.run_path(str(HERE / study / "report.py"))
    groups = list(report["groups"]())
    for name, samples in groups:
        host = "gpui" if name.startswith("gpui") else "rune"
        if "-minus-gpui" in name:
            host = "paired"
        if set(samples) != set(range(blocks)):
            raise ValueError(f"incomplete blocks for {study} {name}")
        for metric in dict.fromkeys(key for sample in samples.values() for key in sample):
            values = [s[metric] for s in samples.values() if metric in s]
            # Some recordings end before exact green. Keep the early
            # thresholds paired across every block and report exact coverage.
            n = len(values) if study == "input-pacing" and metric == "exact" else blocks
            signed = "-minus-" in name or metric in (
                "drift", "post_to_ready", "ready_to_dispatch",
                "up_return_to_dispatch", "up_to_dispatch", "down_to_dispatch",
                "display_to_callback", "pts_offset", "acquire",
                "commit_to_callback", "dispatch_to_commit", "tick_to_dispatch", "withheld_to_dispatch",
            )
            emit(study, "guest", host, name, metric, "us",
                 distribution(values, n, signed=signed), HERE / study / source)
    if study == "input-restart":
        eligible_restarts(emit, dict(groups))


def eligible_restarts(emit, groups):
    """Keep the observed stopped-link pairs separate from the full balanced schedule."""
    path = HERE / "input-restart/matched.csv"
    for row in read_csv(path.read_text()):
        name, key = row["comparison"], row["metric"]
        blocks = [int(b) for b in row["blocks"].split()]
        if blocks != sorted(set(blocks)):
            raise ValueError(f"duplicate or unordered restart blocks for {name}")
        values = [groups[name][block][key] for block in blocks]
        stats = distribution(values, int(row["n"]), signed=True)
        if stats[2] != float(row["median"]):
            raise ValueError(f"inconsistent restart median for {name} {key}")
        emit("input-restart-eligible", "guest", "rune", name, key, "us", stats, path)


def review_scale(emit, study="review-scale", *, repeat=False, scope="test-window"):
    """Keep sizes and live row counts distinct. Each run has one preview per decision."""
    directory = HERE / "raw" / study
    if repeat:
        directory /= "repeat"
        study += "-repeat"
    path = directory / "samples.csv"
    groups = defaultdict(dict)
    for row in read_csv(path.read_text()):
        key = tuple(row[k] for k in ("renderer", "arm", "layout", "rows", "consumers"))
        trial = row["run"], row["phase"]
        if trial in groups[key]:
            raise ValueError(f"duplicate preview {key} {trial}")
        groups[key][trial] = row
    metrics = set()
    for summary in read_csv((directory / "summary.csv").read_text()):
        key = tuple(summary[k] for k in ("renderer", "arm", "layout", "rows", "consumers"))
        host, arm, layout, rows, consumers = key
        metric = summary["metric"]
        if (key, metric) in metrics:
            raise ValueError(f"duplicate summary {key} {metric}")
        metrics.add((key, metric))
        values = [float(r[metric + "_us"]) for r in groups[key].values()]
        stats = distribution(values, int(summary["n"]))
        for column, value in (("min_us", stats[1]), ("median_us", stats[2]), ("max_us", stats[4])):
            if f"{value:.1f}" != summary[column]:
                raise ValueError(f"inconsistent {column} {key} {metric}")
        if sum(t > 8330 for t in values) != int(summary["over_8330_us"]):
            raise ValueError(f"inconsistent budget count {key} {metric}")
        emit(study, scope, host, f"{arm}-{layout}-{rows}x{consumers}",
             metric, "us", stats, path)
    expected = {(key, name) for key in groups for name in
                ("reply", "capture", "prepare", "collect", "replay", "complete")}
    if not groups or metrics != expected:
        raise ValueError("incomplete preview summaries")


def capture_split(emit, study="capture-budget", series="capture-split"):
    path = HERE / "raw" / study / "core.csv"
    groups = defaultdict(dict)
    for row in read_csv(path.read_text()):
        key = row["layout"], row["rows"]
        if int(row["pass"]) in groups[key]:
            raise ValueError(f"duplicate pass for {key}")
        groups[key][int(row["pass"])] = row
    for (layout, rows), trials in groups.items():
        if set(trials) != set(range(1, 13)):
            raise ValueError(f"incomplete passes for {layout} {rows}")
        for metric in ("debug", "guard", "clone"):
            values = [float(row[metric + "_us"]) for row in trials.values()]
            emit(series, "core", "rust", f"{layout}-{rows}", metric, "us",
                 distribution(values, len(trials)), path)


def preview_processes(emit, study):
    """Preview timings share a process. Keep the high-water mark at process granularity."""
    directory = HERE / "raw" / study
    reader = study == "reader-replay"
    sources = ["samples.csv", "controls.csv"]
    if reader:
        sources.extend(("clean.csv", "repeat.csv", "repeat.jsonl"))
    sources.append("processes.csv")
    expected = {}
    for source in sources:
        path = directory / source
        processes = source in ("processes.csv", "repeat.jsonl")
        groups = defaultdict(dict)
        if source == "repeat.jsonl":
            rows = (json.loads(line) for line in path.read_text().splitlines())
        else:
            rows = read_csv(path.read_text())
        for row in rows:
            prefix = ""
            if reader:
                mode = row.get("profile", "profile")
                if mode not in ("clean", "profile"):
                    raise ValueError(f"unknown reader mode {mode}")
                if source in ("clean.csv", "repeat.csv", "repeat.jsonl"):
                    mode = path.stem
                prefix = mode + "-"
            key = row["case"], prefix + row["arm"]
            trial = (str(row["run"]), row.get("phase"))
            if trial in groups[key]:
                raise ValueError(f"duplicate replay record {key} {trial}")
            groups[key][trial] = row
        if not groups:
            raise ValueError(f"empty replay file {path}")
        for (case, arm), trials in groups.items():
            runs = {run for run, _ in trials}
            if processes:
                if expected.pop((case, arm), None) != runs:
                    raise ValueError(f"unmatched replay processes {case} {arm}")
            else:
                if (case, arm) in expected:
                    raise ValueError(f"repeated preview group {case} {arm}")
                if set(trials) != {(run, phase) for run in runs for phase in ("stale", "apply", "undo")}:
                    raise ValueError(f"missing preview phase {case} {arm}")
                expected[case, arm] = runs
            for column in next(iter(trials.values())):
                if column.endswith("_us"):
                    unit, scale = "us", 1
                elif column.endswith("_bytes"):
                    unit, scale = "bytes", 1
                elif column.endswith("_s"):
                    unit, scale = "ms", 1000
                elif column == "tables":
                    unit, scale = "count", 1
                else:
                    continue
                metric = column.rsplit("_", 1)[0]
                values = [float(r[column]) * scale for r in trials.values()]
                if not all(map(isfinite, values)):
                    raise ValueError(f"nonfinite replay {column}")
                emit(study, "core", "rust", f"{arm}-{case}", metric, unit,
                     distribution(values, len(trials)), path)
    if expected:
        raise ValueError("missing worker processes")


def replay_stages(emit):
    preview_processes(emit, "replay-stages")
    # The helper starts cold on each preview. Count lookups per process and
    # sum both draws within each preview before taking a median.
    path = HERE / "raw/replay-stages/draws.csv"
    pool = defaultdict(lambda: defaultdict(int))
    for row in read_csv(path.read_text()):
        condition = f"{row['arm']}-{row['case']}"
        for stage in ("hits", "misses", "setup_us", "luau_us", "read_us"):
            trial = (row["run"], row["phase"] if stage.endswith("_us") else None)
            for side in ("baseline", "candidate"):
                value = row[f"{side}_{stage}"]
                # Accumulate the original integer nanoseconds before converting to µs.
                pool[condition, stage][trial] += round(float(value) * 1000) if trial[1] else int(value)
    for (condition, stage), trials in pool.items():
        duration = stage.endswith("_us")
        metric = "draw_" + stage.removesuffix("_us") if duration else "bytecode_" + stage
        values = [n / 1000 if duration else n for n in trials.values()]
        emit("replay-stages", "core", "rust", condition, metric, "us" if duration else "count",
             distribution(values, len(trials)), path)


def gesture_pairs(path, *, stream=False):
    """Pair within the same block and gesture, including restarts that deferred input."""
    groups = defaultdict(dict)
    for row in read_csv(path.read_text()):
        condition = f'{row["arm"]}-stream' if stream else row["condition"]
        block = int(row["block"])
        if block < 0 or block in groups[condition]:
            raise ValueError(f"pilot or duplicate drain trial {condition} {block}")
        groups[condition][block] = row
    holds = ("stream",) if stream else ("short", "long")
    if set(groups) != {f"{arm}-{hold}" for arm in ("base", "candidate") for hold in holds}:
        raise ValueError("incomplete Rune gesture schedule")
    blocks = sorted(groups[f"base-{holds[0]}"])
    if not blocks or blocks != list(range(len(blocks))) or any(sorted(group) != blocks for group in groups.values()):
        raise ValueError("unmatched Rune gesture blocks")
    return {
        hold: [(groups[f"base-{hold}"][i], groups[f"candidate-{hold}"][i]) for i in blocks]
        for hold in holds
    }


def paired_values(emit, study, host, condition, metric, pairs, path, arms, *, scope="guest", unit="us"):
    """Store the two distributions and the matched changes in the same units."""
    first, second = arms
    base, candidate = zip(*pairs, strict=True)
    delta = [b - a for a, b in pairs]
    for arm, values in ((first, base), (second, candidate), (f"{second}-minus-{first}", delta)):
        if not all(map(isfinite, values)):
            raise ValueError(f"nonfinite {study} {metric}")
        emit(study, scope, host, f"{arm}-{condition}", metric, unit,
             distribution(values, len(pairs), signed=True), path)


def drain_window(emit, study="drain-window"):
    path = HERE / study / "trials.csv"
    metrics = ("up_press", "up_send", "up_admit", "up_acquire", "up_commit", "gap",
               "up_callback", "up_display")
    if study == "drain-async":
        metrics += ("up_read", "up_start", "up_finish", "up_publish", "compute", "cpu",
                    "send_start", "up_first_commit", "finish_commit", "first_gap",
                    "up_green_callback", "up_green_display", "posted_hold", "post_up",
                    "post_start", "post_finish", "post_callback", "min_following_gap")
    for hold, pairs in gesture_pairs(path).items():
        for metric in metrics:
            key = metric + "_us"
            times = [(float(a[key]), float(b[key])) for a, b in pairs]
            paired_values(emit, study, "rune", hold, metric, times, path, ("base", "candidate"))


def drain_stream(emit):
    """Each burst pair shares one window. Pair window summaries by launch block."""
    path = HERE / "drain-stream/trials.csv"
    windows = gesture_pairs(path, stream=True)["stream"]
    counts = ("posts", "actions", "missed", "duplicates", "ordered", "waits", "restart_waits", "early",
              "commits", "under_period", "tight_gaps", "ticks", "stops", "idle_ticks",
              "idle_commits", "idle_polls", "captures", "green", "busy", "backlog")
    times = ("up_send", "max_up_send", "up_finish", "period", "min_gap", "median_gap",
             "last_commit", "last_tick", "last_stop", "idle_delay", "idle", "green", "error")
    for unit, metrics in (("count", counts), ("us", times)):
        for metric in metrics:
            key = metric if unit == "count" else metric + "_us"
            pairs = [(float(a[key]), float(b[key])) for a, b in windows]
            label = "reached_green" if key == "green" else metric
            paired_values(emit, "drain-stream", "rune", "stream", label, pairs, path,
                          ("base", "candidate"), unit=unit)


def burst_positions(path):
    """Match the two eight-click bursts by block, burst and position."""
    positions = defaultdict(dict)
    for row in read_csv(path.read_text()):
        block, seq, arm = int(row["block"]), int(row["seq"]), row["arm"]
        burst, offset = divmod(seq-1, 8)
        cell = positions[offset+1]
        if block < 0 or burst not in (0, 1) or seq != int(row["expected_seq"]):
            raise ValueError("invalid burst sequence")
        if (block, burst, arm) in cell:
            raise ValueError("duplicate burst action")
        send, start, finish = (float(row[f"up_{stage}_us"]) for stage in ("send", "start", "finish"))
        compute = float(row["compute_us"])
        if not 0 <= send <= start <= finish or finish-start != compute:
            raise ValueError("invalid burst timing")
        cell[block, burst, arm] = dict(send=send, wait=start-send, compute=compute, finish=finish)
    blocks = sorted({b for cell in positions.values() for b, _, _ in cell})
    keys = [(b, i) for b in blocks for i in range(2)]
    expected = {(b, i, arm) for b, i in keys for arm in ("base", "candidate")}
    if sorted(positions) != list(range(1, 9)) or any(set(cell) != expected for cell in positions.values()):
        raise ValueError("unmatched burst positions")
    return {
        pos: [(cell[b, i, "base"], cell[b, i, "candidate"]) for b, i in keys]
        for pos, cell in sorted(positions.items())
    }


def burst_costs(emit):
    path = HERE / "drain-stream/events.csv"
    for pos, rows in burst_positions(path).items():
        for metric in rows[0][0]:
            pairs = [(a[metric], b[metric]) for a, b in rows]
            paired_values(emit, "drain-stream", "rune", f"position-{pos}", metric, pairs,
                          path, ("base", "candidate"))


def reader_launches(path):
    """Collapse adjacent draws within each process before comparing reader builds."""
    launches = defaultdict(lambda: defaultdict(list))
    arms = ("baseline", "candidate")
    for row in read_csv(path.read_text()):
        key = row["host"], row["round"], row["arm"]
        if key[0] not in ("gpui", "rune") or key[2] not in arms:
            raise ValueError(f"unexpected reader cell {key}")
        launches[key][row["phase"]].append(row)
    result = {}
    for host in ("gpui", "rune"):
        rounds = sorted({r for h, r, _ in launches if h == host}, key=int)
        if not rounds:
            raise ValueError(f"no reader launches for {host}")
        for number in rounds:
            for arm in arms:
                phases = launches[host, number, arm]
                if set(phases) != {"cold", "settle", "warm"}:
                    raise ValueError(f"incomplete reader launch {host} {number} {arm}")
                if len({r["run"] for rows in phases.values() for r in rows}) != 1:
                    raise ValueError(f"multiple launches for {host} {number} {arm}")
                for phase, rows in phases.items():
                    values = [(float(r["view_us"]), float(r["read_us"])) for r in rows]
                    if any(not isfinite(t) or t < 0 for pair in values for t in pair):
                        raise ValueError("invalid checked view duration")
                    result[host, number, arm, phase] = {
                        "view": median(t[0] for t in values),
                        "read": median(t[1] for t in values),
                        "view_and_read": median(sum(t) for t in values),
                    }
    return result


def reader_hosts(emit):
    path = HERE / "raw/reader-hosts/samples.csv"
    launches = reader_launches(path)
    arms = ("baseline", "candidate")
    for host in ("gpui", "rune"):
        rounds = sorted({r for h, r, _, _ in launches if h == host}, key=int)
        for phase in ("cold", "settle", "warm"):
            for metric in ("view", "read", "view_and_read"):
                pairs = [tuple(launches[host, r, arm, phase][metric] for arm in arms) for r in rounds]
                paired_values(emit, "reader-hosts", host, phase, metric, pairs, path, arms)


def paired_reader(emit):
    """Use a process as the sampling unit for both reader orders and duplicate reads."""
    study = "reader-paired"
    for control in (False, True):
        path = HERE / "raw" / study / ("controls.csv" if control else "samples.csv")
        arms = ("first", "second") if control else ("baseline", "candidate")
        orders = ("AA", "BB") if control else ("AB", "BA")
        samples = defaultdict(lambda: defaultdict(list))
        for row in read_csv(path.read_text()):
            phase, order = row["phase"], row["order"]
            if order not in orders or phase not in ("cold", "settle", "warm"):
                raise ValueError(f"unexpected traversal {phase} {order}")
            if phase == "settle":
                continue
            times = tuple(float(row[a + "_us"]) for a in arms)
            if not all(isfinite(t) and t > 0 for t in times):
                raise ValueError("invalid traversal times")
            samples[f"{phase}-{order}"][row["process"]].append(times)
            if not control:
                samples[phase][row["process"]].append(times)
        for order in orders:
            if not samples[f"warm-{order}"]:
                raise ValueError(f"missing reader order {order}")
        if not control and samples["warm-AB"].keys() != samples["warm-BA"].keys():
            raise ValueError("reader orders cover different processes")
        for condition, launches in sorted(samples.items()):
            pairs = [tuple(map(median, zip(*rows, strict=True))) for rows in launches.values()]
            paired_values(emit, study, "rust", condition, "read", pairs, path, arms, scope="core")
