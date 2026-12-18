"""Measurements with balanced reader order and controlled worker service."""
from collections import defaultdict
from math import isfinite
from statistics import median

from benchmark_series import HERE, distribution, paired_values, read_csv


def alternating_windows(path):
    """Pair like selections in groups of four, then give each launch one vote."""
    launches = defaultdict(dict)
    for row in read_csv(path.read_text()):
        if row["phase"] != "warm":
            continue
        key = row["host"], int(row["launch"])
        draw = int(row["draw"])
        if draw in launches[key]:
            raise ValueError("repeated draw")
        launches[key][draw] = row
    if set(launches) != {(host, i) for host in ("gpui", "rune") for i in range(1, 9)}:
        raise ValueError("incomplete launch schedule")
    result = defaultdict(list)
    for (host, launch), draws in sorted(launches.items()):
        if sorted(draws) != list(range(4, 28)):
            raise ValueError("incomplete warm window")
        samples = defaultdict(list)
        for start in range(4, 28, 4):
            for n in (start, start+1):
                a, b = sorted((draws[n], draws[n+2]), key=lambda r: r["arm"])
                if (a["arm"], b["arm"]) != ("A", "B") or a["selected"] != b["selected"]:
                    raise ValueError("unmatched reader state")
                for metric in ("view", "read", "combined", "post_to_marker"):
                    if metric == "post_to_marker":
                        x, y = (int(r["display_us"]) - int(r["post_us"]) for r in (a, b))
                    else:
                        x, y = (float(r[metric + "_us"]) for r in (a, b))
                    if not all(isfinite(t) and t > 0 for t in (x, y)):
                        raise ValueError("invalid observation")
                    samples[metric].append((x, y, y-x))
        for metric, pairs in samples.items():
            baseline, candidate, difference = map(median, zip(*pairs, strict=True))
            result[host, metric].append((launch, baseline, candidate, difference))
    return result


def alternate(emit):
    path = HERE / "raw/reader-alternate/samples.csv"
    for (host, metric), windows in alternating_windows(path).items():
        for column, name in enumerate(("baseline", "candidate", "candidate-minus-baseline"), 1):
            values = [row[column] for row in windows]
            emit("reader-alternate", "guest", host, name + "-warm", metric, "us",
                 distribution(values, len(windows), signed=True), path)


def service_pairs(path, *, column="arm", arms=("base", "candidate"), blocks=range(6)):
    """Match windows within each service target, regardless of launch order."""
    groups = defaultdict(dict)
    for row in read_csv(path.read_text()):
        service = int(row["service_ms"])
        key = int(row["block"]), row[column]
        if key in groups[service]:
            raise ValueError("duplicate service window")
        groups[service][key] = row
    expected = {(i, arm) for i in blocks for arm in arms}
    if set(groups) != {8, 65} or any(set(group) != expected for group in groups.values()):
        raise ValueError("incomplete service schedule")
    return {ms: [tuple(group[i, arm] for arm in arms) for i in blocks]
            for ms, group in sorted(groups.items())}


def service_controls(emit):
    service_windows(emit, "drain-arrival", "arm", ("base", "candidate"), ("base", "candidate"), 6)
    service_windows(emit, "drain-control", "arm", ("base", "candidate"), ("base", "candidate"), 6)
    service_windows(emit, "drain-identity", "motion", ("0", "1"), ("control", "motion"), 4)


def service_windows(emit, study, column, arms, names, count):
    path = HERE / study / "trials.csv"
    for ms, pairs in service_pairs(path, column=column, arms=arms, blocks=range(count)).items():
        for key in pairs[0][0]:
            if key in ("block", column, "service_ms"):
                continue
            unit = "us" if key.endswith("_us") else "count"
            metric = "reached_green" if key == "green" else key.removesuffix("_us")
            values = [(float(a[key]), float(b[key])) for a, b in pairs]
            paired_values(emit, study, "rune", f"service-{ms}ms", metric, values,
                          path, names, unit=unit)


BINDINGS = HERE / "raw/binding-cost/pairs.csv"


def binding_pairs(path=BINDINGS):
    """A process pair is the unit of comparison, even for the tail of a draw."""
    groups = defaultdict(dict)
    for r in read_csv(path.read_text()):
        key = r["mode"], r["metric"]
        pair = int(r["pair"])
        order = r["order"]
        if pair in groups[key] or order not in ("AB", "BA"):
            raise ValueError("invalid binding pair")
        times = tuple(float(r[k]) for k in ("stock_us", "revised_us", "delta_us"))
        if not all(map(isfinite, times)) or abs(times[1] - times[0] - times[2]) > 0.001:
            raise ValueError("inconsistent redraw costs")
        groups[key][pair] = (order, *times)
    expected = {(mode, metric) for mode in ("ordinary", "pointer", "space")
                for metric in ("draw", "draw_p95", "dispatch", "cycle")
                if (mode, metric) != ("ordinary", "dispatch")}
    if set(groups) != expected:
        raise ValueError("missing binding condition")
    for cell in groups.values():
        if sorted(cell) != list(range(24)) or sum(r[0] == "AB" for r in cell.values()) != 12:
            raise ValueError("unbalanced build order")
    return groups


def binding_costs(emit, study="binding-cost"):
    path = HERE / "raw" / study / "pairs.csv"
    for (mode, metric), runs in sorted(binding_pairs(path).items()):
        for order in (None, "AB", "BA"):
            pairs = [(a, b) for key, a, b, _ in runs.values() if not order or key == order]
            condition = f"{mode}-{order}" if order else mode
            paired_values(emit, study, "gpui", condition, metric, pairs,
                          path, ("stock", "revised"), scope="test-window")


def motion_windows(path):
    """Separate submissions between inputs from those after the final input."""
    windows = defaultdict(dict)
    for row in read_csv(path.read_text()):
        launch, draw = int(row["launch"]), int(row["draw"])
        speed = int(launch in (1, 2, 7, 8))
        window = windows[row["host"], launch]
        if draw in window or int(row["speed"]) != speed or int(row["commits"]) < 0:
            raise ValueError("invalid motion interval")
        window[draw] = int(row["commits"])
    if set(windows) != {(host, n) for host in ("gpui", "rune") for n in range(1, 9)}:
        raise ValueError("incomplete motion launches")
    groups = defaultdict(list)
    for (host, launch), window in sorted(windows.items()):
        if sorted(window) != list(range(3, 28)):
            raise ValueError("missing motion interval")
        speed = int(launch in (1, 2, 7, 8))
        groups[host, speed, "between"].append(sum(window.values()) - window[27])
        groups[host, speed, "tail"].append(window[27])
    return groups


def motion_costs(emit):
    for study in ("reader-motion", "reader-instant"):
        path = HERE / "raw" / study / "samples.csv"
        for (host, speed, metric), counts in motion_windows(path).items():
            emit(study, "guest", host, f"speed-{speed}", metric, "count",
                 distribution(counts, 4), path)


def wake_costs(emit):
    """Each launch contributes once, including launches with zero trace gaps."""
    for study in ("rune-wakes", "notify", "trace-guest"):
        path = HERE / study / "trials.csv" if study == "rune-wakes" else HERE / "raw" / study / "windows.csv"
        groups = defaultdict(list)
        for row in read_csv(path.read_text()):
            if study == "trace-guest":
                if int(row["block"]) < 0:
                    continue
                label = f'{row["mode"]}-{row["service_ms"]}ms'
                fields = ("gaps", "mixed", "delivered")
            else:
                arm = row["arm" if study == "rune-wakes" else "version"]
                label = f'{arm}-speed-{row["speed"]}'
                fields = ("between", "final", "commits", "after500")
            for key in fields:
                groups[label, key].append(int(row[key]))
        for (label, key), values in sorted(groups.items()):
            emit(study, "guest", "rune", label, key, "count", distribution(values, 4), path)

    # Never substitute a predicted refresh period for the drawable's own target.
    for prefix, label in (("", "original"), ("repeat-", "repeat")):
        path = HERE / "raw/reader-hardware" / (prefix + "targets.csv")
        launches = defaultdict(list)
        for row in read_csv(path.read_text()):
            if not row["run"].startswith("pilot"):
                launches[row["run"]].append(row)
        for key in ("commit_slack_us", "gpu_slack_us"):
            values = [distribution([float(r[key]) for r in rows], 3, signed=True)[2]
                      for rows in launches.values()]
            emit("reader-hardware", "detached", "metal", label, key, "us",
                 distribution(values, 4, signed=True), path)


def repeat_costs(emit):
    """Pair only like launches within a run, preserving both observation windows."""
    for study, runs in (("notify-repeat", ("original", "repeat")), ("notify-same", ("same",))):
        count_windows(emit, study, runs)


def count_windows(emit, study, runs):
    source = HERE / "raw" / study / "windows.csv"
    pairs = defaultdict(dict)
    for row in read_csv(source.read_text()):
        n = int(row["launch"])
        speed = int(n in (1, 2, 7, 8))
        key = row["run"], speed
        arm = row["version"]
        group = pairs[key].setdefault(n, {})
        if arm in group or arm not in ("before", "after") or speed != int(row["speed"]):
            raise ValueError("unexpected repeat arm")
        group[arm] = row
    if set(pairs) != {(run, speed) for run in runs for speed in (0, 1)}:
        raise ValueError("incomplete repeat")
    for (run, speed), group in sorted(pairs.items()):
        if sorted(group) != ([1, 2, 7, 8] if speed else [3, 4, 5, 6]) or any(len(p) != 2 for p in group.values()):
            raise ValueError("unpaired launch")
        for metric in ("between", "matched", "post_to_post", "final", "total", "gaps_over_25ms",
                       "post_span_us", "observed_us", "median_gap_us"):
            values = [(float(p["before"][metric]), float(p["after"][metric])) for p in group.values()]
            unit = "us" if metric.endswith("_us") else "count"
            paired_values(emit, study, "rune", f"{run}-speed-{speed}",
                          metric.removesuffix("_us"), values, source, ("before", "after"), unit=unit)


def peer_costs(emit):
    source = HERE / "notify-peers/events.csv"
    totals = defaultdict(lambda: defaultdict(int))
    for row in read_csv(source.read_text()):
        key = int(row["block"]), row["arm"]
        if row["source"] == "shell" and row["kind"] == "send":
            for field in ("main_commits", "peer_commits", "main_updates", "peer_updates"):
                totals[field][key] += int(row[field])
    for field, values in sorted(totals.items()):
        if set(values) != {(i, arm) for i in (0, 1) for arm in ("before", "after")}:
            raise ValueError("unpaired peer launches")
        pairs = [(values[i, "before"], values[i, "after"]) for i in (0, 1)]
        paired_values(emit, "notify-peers", "rune", "shell-send", field, pairs, source,
                      ("before", "after"), unit="count")


def present_costs(emit):
    source = HERE / "raw/reader-present/pairs.csv"
    groups = defaultdict(dict)
    for row in read_csv(source.read_text()):
        window = groups[int(row["launch"])]
        draw = int(row["draw"])
        if draw in window:
            raise ValueError("duplicate state")
        window[draw] = row
    if sorted(groups) != list(range(1, 5)) or any(sorted(g) != list(range(4, 12)) for g in groups.values()):
        raise ValueError("incomplete presentation comparison")
    for host in ("gpui", "rune", "rune_minus_gpui"):
        # For the difference, pair individual states before taking the median.
        field = "rune_minus_gpui_us" if host == "rune_minus_gpui" else host + "_read_commit_us"
        votes = [median(float(row[field]) for row in window.values()) for window in groups.values()]
        delta = host == "rune_minus_gpui"
        emit("reader-present", "guest", "paired" if delta else host,
             "rune-minus-gpui" if delta else "warm", "read_commit", "us",
             distribution(votes, 4, signed=delta), source)


def relay_costs(emit):
    """The corrected pane includes the border. Earlier pilots measured inside it."""
    path = HERE / "raw/relay-runtime/cost-border.log"
    arms = ("below", "before", "inline")
    samples = {name: [] for name in arms}
    records = (line.split(",") for line in path.read_text().splitlines() if line.startswith("relay_ns,"))
    for index in range(200):
        for offset in range(len(arms)):
            arm = arms[(index + offset) % len(arms)]
            row = next(records, [])
            if len(row) != 4 or row[1:3] != [str(index), arm] or int(row[3]) <= 0:
                raise ValueError(f"missing or unbalanced Relay round {index} for {arm}")
            samples[arm].append(int(row[3]))
    if next(records, None):
        raise ValueError("extra Relay samples")
    for name, values in samples.items():
        emit("relay-runtime", "core", "shared", name, "selection_publication", "ns",
             distribution(values, 200), path)


def visible_costs(emit):
    """Diagnostics from debug suites, including concurrent tests and forced settling."""
    for host in ("GPUI", "Rune"):
        path = HERE / f"raw/visible-review/{host.lower()}-final.log"
        records = path.read_text().splitlines()
        for phase, count in (("preview", 171), ("applied", 16), ("undone", 3)):
            values = [float(line.split()[-1].removesuffix("ms")) for line in records
                      if line.startswith(f"{phase} in ") and line.endswith("ms")]
            emit("visible-review", "debug-provider", host.lower(), "concurrent-suite",
                 phase, "ms", distribution(values, count), path)
        for suffix, label in (("", "first"), ("-repeat", "repeat")):
            path = HERE / f"raw/visible-integrated/{host}{suffix}.log"
            values = [int(line.split("settled_us=")[1]) for line in path.read_text().splitlines()
                      if line.startswith(f"relay_input,{host},")]
            emit("visible-integrated", "debug-headless", host.lower(), label,
                 "search_and_select_with_forced_settling", "us", distribution(values, 6), path)


def unified_costs(emit):
    """Separate provider diagnostics from GPUI pointer-through-draw work."""
    for host in ("gpui", "rune"):
        log = HERE / f"raw/unified-review/{host}.log"
        records = log.read_text().splitlines()
        for phase, count in (("answer", 3), ("preview", 179), ("applied", 17), ("undone", 4)):
            values = [float(line.split()[-1].removesuffix("ms")) for line in records
                      if line.startswith(f"{phase} in ") and line.endswith("ms")]
            emit("unified-review", "debug-provider", host, "concurrent-suite",
                 phase, "ms", distribution(values, count), log)

    for suffix in ("-pilot", "-lint", "", "-repeat"):
        path = HERE / f"raw/unified-integrated/clicks{suffix}.csv"
        studio_clicks(emit, path, "unified-integrated" + suffix)


def studio_clicks(emit, path, study):
    rows = read_csv(path.read_text())
    arms = ("previous", "unified")
    expected = [(block, order, arm, click, ("design", "release")[click % 2])
                for block in range(8)
                for order, arm in enumerate(arms if block % 2 == 0 else reversed(arms))
                for click in range(28)]
    observed = [(int(r["block"]), int(r["order"]), r["arm"], int(r["click"]), r["row"])
                for r in rows]
    if observed != expected or any(int(r["us"]) <= 0 for r in rows):
        raise ValueError("invalid Studio launch order, row or duration")
    blocks = defaultdict(list)
    for row in rows:
        if int(row["click"]) >= 4:
            blocks[int(row["block"]), row["arm"]].append(int(row["us"]))
    for arm in arms:
        samples = [value for block in range(8) for value in blocks[block, arm]]
        emit(study, "debug-headless", "gpui", arm, "open_and_draw",
             "us", distribution(samples, 192), path)
    deltas = [median(blocks[i, "unified"]) - median(blocks[i, "previous"]) for i in range(8)]
    emit(study, "debug-headless", "gpui", "unified-minus-previous",
         "paired_median_open_and_draw", "us", distribution(deltas, 8, signed=True), path)
