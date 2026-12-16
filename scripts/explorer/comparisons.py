"""Build chart data for the renderer studies without running a UI or a benchmark."""

import csv
from io import StringIO
import json
from math import ceil
from pathlib import Path
import re
import runpy
from statistics import median

from authoring import report as files_authoring
from authoring.controls import campaign
from desktop import desktop_report
import inspection_latency
from presentation import analyze, pixel_report
from report import series

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
LIVE = HERE / "raw/live"
HOSTS = ("gpui", "rune")


def read_csv(text):
    return list(csv.DictReader(StringIO(text)))


def embedded(study):
    """Some headless recordings originally shipped inside the study notes."""
    text = (ROOT / f"plans/{study}.md").read_text()
    return re.findall(r"^```csv\n(.*?)^```", text, flags=re.M | re.S)


def gpui_reload():
    text = (ROOT / "plans/incremental-gpui.md").read_text()
    pattern = r"^\| (\d+) \| (baseline|incremental)" + r" \| (\d+)" * 6 + r" \|$"
    rows = re.findall(pattern, text, re.M)
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["series", "pair", "build", "wake_us", "checked_us", "event_us",
                     "start_us", "end_us", "frame_us"])
    if len(rows) != 32:
        raise ValueError("expected two GPUI studies of eight pairs")
    for index, row in enumerate(rows):
        pair, arm, wake, checked, event, start, end, frame = row
        expected = "baseline" if index % 4 in (0, 3) else "incremental"
        if (int(pair) != index % 16 // 2 + 1 or arm != expected
                or not 0 < int(event) <= int(start) <= int(end) <= int(frame)
                or not 0 < int(wake) <= int(checked) <= int(frame)):
            raise ValueError(f"inconsistent GPUI recording {row}")
        writer.writerow(["final" if index < 16 else "initial", *row])
    return out.getvalue()


def original_gpui(study, columns, count):
    text = (ROOT / f"plans/{study}.md").read_text()
    rows = [line[2:-2].split(" | ") for line in text.splitlines()
            if re.match(r"^\| \d+ \| ", line)]
    if len(rows) != count or any(len(row) != len(columns) for row in rows):
        raise ValueError(f"incomplete {study} measurements")
    output = StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(columns)
    writer.writerows(rows)
    return output.getvalue()


def review_frames():
    """Keep each write receipt with its host-specific observation, if any."""
    text = (ROOT / "plans/review-frames.md").read_text()
    rows = [[cell.strip() for cell in line.split("|")[1:-1]] for line in text.splitlines()
            if line.startswith(("| GPUI |", "| Rune |"))]
    cases = {"Approved": "600", "Conflict": "700", "Replaced": "700", "Denied": ""}
    expected = {(h, case) for h in ("GPUI", "Rune") for case in cases}
    if len(rows) != len(expected) or {(r[0], r[1]) for r in rows} != expected:
        raise ValueError("incomplete reviewed edit trace")
    for host, case, receipt, watch, begin, end, observed, frame, weight in rows:
        if int(receipt) < 0 or weight != cases[case]:
            raise ValueError(f"invalid {host} result for {case}")
        if case == "Denied":
            if any((watch, begin, end, observed, frame)):
                raise ValueError("denied edits have no new frame")
        elif not (0 < int(watch) <= int(begin) <= int(end) <= int(observed)
                  and int(receipt) <= int(begin) and int(frame) > 0):
            raise ValueError(f"unexpected {host} event order for {case}")
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["host", "case", "receipt_us", "watch_us", "begin_us", "end_us",
                     "observed_us", "frame", "weight"])
    writer.writerows(rows)
    return out.getvalue()


def module_watch(series):
    """Join matching apply and undo records, retaining both hosts' clock boundaries."""
    output = StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["pair", "host", "mode", "phase", "receipt_ns", "event_ns", "start_ns",
                     "frame_ns", "event_to_start_ns", "start_to_frame_ns"])
    raw = (LIVE / f"module-watch-{series}-v1.log").read_text()
    runs = iter(raw.split("run,")[1:])
    for pair in range(1, 5):
        for host in (("GPUI", "Rune") if pair % 2 else ("Rune", "GPUI")):
            for arm in (("Full", "Mod") if pair in (1, 4) else ("Mod", "Full")):
                name, *lines = next(runs).splitlines()
                if name != f"Watch{pair}{host}{arm}" or not lines[-1].startswith("test result: ok. 1 passed"):
                    raise ValueError(f"unexpected watcher run {name}")
                times = [line.split(",") for line in lines
                         if line.startswith(("files_gpui_us,", "files-joined-ns,"))]
                for phase, row in zip(("apply", "undo"), times, strict=True):
                    if host == "GPUI":
                        expected = ["files_gpui_us", phase, "Full" if arm == "Full" else "Applied"]
                        receipt, event, start, end, frame = [int(t) * 1000 for t in row[3:8]]
                    else:
                        expected = ["files-joined-ns", "Rune", "ordinary" if arm == "Full"
                                    else "incremental", phase]
                        receipt, event, start, frame = map(int, row[4:8])
                        end = frame
                    if (row[:len(expected)] != expected or not 0 < event <= start <= end <= frame
                            or not 0 < receipt <= start):
                        raise ValueError(f"inconsistent watcher timing in {name} {phase}")
                    writer.writerow([pair, host.lower(), arm.lower(), phase, receipt, event,
                                     start, frame, start - event, frame - start])
    if next(runs, None) is not None:
        raise ValueError("extra watcher run")
    return output.getvalue()


def peer_clicks():
    """Use only the two complete blocks. Preserve the pairing key and first clicks."""
    output = StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["source", "block", "host", "arm", "click", "first_us", "near_us"])
    for block, name in ((1, "second"), (0, "first")):
        path = HERE / f"raw/desktop-peer/{name}.jsonl"
        for line in path.read_text().splitlines():
            row = json.loads(line)
            if row["block"] != block or len(row["traces"]) != 6:
                raise ValueError(f"incomplete two-window trial in {name}")
            arm = "blocked" if row["blocked"] else "done"
            for i, trace in enumerate(row["traces"]):
                at = pixel_report.crossing(trace, green=i % 2 == 0, picked=True)
                writer.writerow([path.name, block, row["host"], arm, i + 1, at["first"], at["near"]])
    return output.getvalue()


def headless_data():
    """Export the original clocks without conversion, including warmups."""
    files = {
        "incremental-gpui": gpui_reload(),
        "module-watch-initial": module_watch("pairs"),
        "module-watch-second": module_watch("second"),
        "module-watch": module_watch("repeat"),
        "review-frames": review_frames(),
        "reload-gpui": original_gpui("reload-gpui", [
            "run", "shell", "wake_us", "checked_us", "event_us", "start_us", "end_us", "frame_us"
        ], 10),
        "verified-gpui": original_gpui("save-gpui", [
            "run", "sync_key_ms", "worker_key_dispatch_ms", "worker_key_ms",
            "sync_click_ms", "worker_click_dispatch_ms", "worker_click_ms"
        ], 5),
    }
    for study, names in {
        "incremental-rune": ["incremental-rune"],
        "reload-rune": ["reload-rune"],
        "save-gpui": ["save-gpui"],
        "save-rune": ["key-rune", "poll-rune", "save-rune"],
        "capture-hosts": ["capture-original"],
    }.items():
        for name, data in zip(names, embedded(study), strict=True):
            files[name] = data
    return files


def verify_reports():
    """Check the published summaries against the actual frame and click traces."""
    for name, report, args in [
        ("presentation-release", analyze.report, ()),
        ("first-pixel", pixel_report.report, ()),
        ("first-pixel-active", pixel_report.report, (True,)),
    ]:
        buffer = StringIO()
        report(LIVE / f"{name}.jsonl", buffer, *args)
        if buffer.getvalue() != (LIVE / f"{name}.csv").read_text():
            raise ValueError(f"{name} disagrees with the guest trace")
    for mode in ("pairs", "summary", "context"):
        buffer = StringIO()
        inspection_latency.write(mode, None, buffer)
        if buffer.getvalue() != (LIVE / f"inspection-{mode}.csv").read_text():
            raise ValueError(f"inspection-{mode} disagrees with Explorer recordings")


def distribution(values, expected, *, nearest=False, signed=False):
    ordered = sorted(values)
    if len(ordered) != expected or (not signed and min(ordered) < 0):
        raise ValueError(f"expected {expected} valid samples, got {len(ordered)}")
    middle = ordered[ceil(expected / 2) - 1] if nearest else median(ordered)
    return expected, ordered[0], middle, ordered[ceil(.95 * expected) - 1], ordered[-1]


def palette_costs(emit):
    """Matched windows, with two warmup pairs. The two clocks stop at different points."""
    for host, boundary in (("gpui", "paint_callback"), ("rune", "frame_return")):
        path = LIVE / f"journey-7-{host}.csv"
        rows = read_csv(path.read_text())
        keys = [(cycle, key) for cycle in range(10) for key in ("backspace", "n")]
        expected = [(host, pair, str(armed).lower(), cycle, event)
                    for pair in range(14) for armed in (bool(pair % 2), not pair % 2)
                    for cycle, event in [*keys, (0, "idle")]]
        actual = [(r["host"], int(r["pair"]), r["armed"], int(r["cycle"]), r["event"])
                  for r in rows]
        if actual != expected:
            raise ValueError(f"unexpected palette input order in {path.name}")
        by_mode = {}
        for arm, label in (("false", "off"), ("true", "picking")):
            sample = [r for r in rows if int(r["pair"]) >= 2 and r["armed"] == arm]
            timings = [int(r["ns"]) for r in sample if r["event"] != "idle"]
            if min(timings) <= 0:
                raise ValueError(f"missing palette input time in {path.name}")
            by_mode[label] = timings
            emit("palette-inspection", "headless", host, label, f"key_to_{boundary}", "ns",
                 distribution(timings, 240), path)
            for metric in ("views", "draws", "requests", "deadlines"):
                if host == "gpui" and metric == "deadlines":
                    continue
                values = [int(r[metric]) for r in sample if r["event"] == "idle"]
                emit("palette-inspection", "headless", host, label, f"idle_{metric}", "count",
                     distribution(values, 12), path)
        # The order check above guarantees alignment by pair, cycle and key.
        deltas = [on - off for on, off in zip(by_mode["picking"], by_mode["off"], strict=True)]
        emit("palette-inspection", "headless", host, "picking-minus-off", f"key_to_{boundary}",
             "ns", distribution(deltas, 240, signed=True), path)


def desktop_costs(emit, exports):
    """Recompute the recorded guest percentiles before exporting any chart rows."""
    path = HERE / "desktop/summary.csv"
    rows = list(desktop_report.report(desktop_report.RAW))
    if [list(map(str, row)) for row in rows] != list(csv.reader(path.read_text().splitlines()))[1:]:
        raise ValueError("desktop summary disagrees with the guest traces")
    counts = {"complete", "interrupt", "package", "stale", "before_first"}
    for arm, metric, n, low, middle, p95, _, high in rows:
        if metric == "cpu_raw":
            continue  # The probe did not establish the units for these deltas.
        host, _, condition = arm.partition("-")
        emit("desktop-provider", "guest", host, condition or "minimal", metric,
             "count" if metric in counts else "ms", (n, low, middle, p95, high), path)

    path = HERE / "tables/desktop-peer.csv"
    clicks = read_csv(exports["desktop-peer"])
    for host in HOSTS:
        for metric in ("first", "near"):
            groups = {}
            for arm in ("done", "blocked"):
                sample = [r for r in clicks if r["host"] == host and r["arm"] == arm]
                if [(int(r["block"]), int(r["click"])) for r in sample] != [
                        (b, i) for b in (1, 0) for i in range(1, 7)]:
                    raise ValueError(f"incomplete {host} {arm} peer pairs")
                values = [int(r[metric + "_us"]) for r in sample if r["click"] != "1"]
                groups[arm] = values
                emit("desktop-peer", "guest", host, arm, metric, "us",
                     distribution(values, 10), path)
            delta = [b - a for a, b in zip(groups["done"], groups["blocked"], strict=True)]
            emit("desktop-peer", "guest", host, "blocked-minus-done", metric, "us",
                 distribution(delta, 10, signed=True), path)


def tab_costs(emit):
    path = LIVE / "tab-actions.json"
    pairs = json.loads(path.read_text())["workspace"]["private_send_ns_before_after"]
    before, after = zip(*pairs, strict=True)
    for arm, values in (("before", before), ("after", after)):
        emit("private-tabs", "core", "shared", arm, "send", "ns",
             distribution(values, 32), path)
    emit("private-tabs", "core", "shared", "after-minus-before", "send", "ns",
         distribution([b - a for a, b in pairs], 32, signed=True), path)

    path = LIVE / "rune-stack-keys.json"
    record = json.loads(path.read_text())
    samples = {"before": [], "after": []}
    for index, pair in enumerate(record["pairs"]):
        order = ["before", "after"] if index % 2 == 0 else ["after", "before"]
        if list(pair) != order:
            raise ValueError("unexpected Rune process pair order")
        for arm, route in (("before", "mod"), ("after", "stack")):
            rows = pair[arm]["samples"]
            if (pair[arm]["route"] != route or len(rows) != 32
                    or any(row[2:] != [2, 1] for row in rows)):
                raise ValueError(f"inconsistent Rune {arm} dispatch or commit count")
            samples[arm].extend(rows)
    for column, metric in enumerate(record["columns"][:2]):
        summary = record["summary_ns"][metric]
        for arm, rows in samples.items():
            stats = distribution([row[column] for row in rows], 192)
            if stats[2:4] != (summary[arm]["median"], summary[arm]["p95"]):
                raise ValueError(f"unexpected Rune {arm} {metric} summary")
            emit("stack-keys", "debug", "rune", arm, metric, "ns", stats, path)
        deltas = [b[column] - a[column] for a, b in zip(samples["before"], samples["after"], strict=True)]
        stats = distribution(deltas, 192, signed=True)
        if stats[2] != summary["paired_median_delta"]:
            raise ValueError(f"unexpected paired Rune {metric} median")
        emit("stack-keys", "debug", "rune", "after-minus-before", metric, "ns", stats, path)


def authoring_costs(emit):
    record = json.loads(campaign.RAW.read_text())
    campaign.check(record)
    for author in record["authors"]:
        for task, item in author["tasks"].items():
            arm = "declared" if item["declared"] else "ordinary"
            for index, case in enumerate(item["cases"]):
                # The two dialog sequences finish through different paths.
                condition = task if task != "dialog" else ("dismiss", "complete")[index]
                emit("owner-reload", "debug", "shared", f"{condition}-{arm}", "reload",
                     "ns", distribution(case["reload_ns"], 5), campaign.RAW)

    for version in ("pilot", "cost"):
        source = LIVE / f"explain-inputs-{version}.json"
        data = json.loads(source.read_text())
        study = f"guard-{version}"
        for summary in data["summary"]:
            enabled, metric = summary["opt_in"], summary["stage"]
            mode = "opt-in" if enabled else "default"
            medians = {}
            for build in ("before", "after"):
                runs = [r for r in data["runs"] if r["build"] == build]
                samples = [s[metric] for r in runs for s in r["samples"] if s["opt_in"] == enabled]
                if [r["pair"] for r in runs] != list(range(6)) or len(samples) != 6:
                    raise ValueError(f"missing {study} process pairs")
                stats = distribution([v for batch in samples for v in batch], 384)
                if stats[2:4] != (summary[build]["p50"], summary[build]["p95"]):
                    raise ValueError(f"inconsistent {study} {build} summary")
                medians[build] = list(map(median, samples))
                emit(study, "debug", "shared", f"{mode}-{build}", metric, "ns", stats, source)
            changes = [b - a for a, b in zip(medians["before"], medians["after"], strict=True)]
            if changes != summary["paired_deltas"] or median(changes) != summary["paired_median"]:
                raise ValueError(f"inconsistent {study} paired changes")
            emit(study, "debug", "shared", f"{mode}-after-minus-before", metric,
                 "ns", distribution(changes, 6, signed=True), source)
        for key, values in data.get("demo_reads", {}).items():
            emit(study, "debug", "shared", key, "demo-read", "ns", distribution(values, 64), source)


def native_launches(emit):
    directory = HERE / "native-acceptance"
    startup = runpy.run_path(str(directory / "startup.py"))
    source = directory / "startup.csv"
    recorded = list(csv.reader(source.read_text().splitlines()))[1:]
    if recorded != [list(map(str, row)) for row in startup["campaign"]()]:
        raise ValueError("native launch summary differs from recordings")
    for build, metric, count, low, middle, high in recorded:
        host, _, variant = build.partition("-")
        # Six fresh processes per build make the nearest-rank p95 the maximum.
        if count != "6":
            raise ValueError("unexpected native startup sample count")
        emit("native-launch", "guest", host, variant or "baseline", metric,
             "count" if metric.startswith("idle_") else "us",
             (count, low, middle, high, high), source)


def comparisons(exports):
    """Each row is one distribution. Signed changes retain their original unit."""
    verify_reports()
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["study", "scope", "host", "condition", "metric", "unit",
                     "center_method", "n", "min", "center", "p95", "max", "source"])

    def emit(study, scope, host, condition, metric, unit, stats, path, center="median"):
        writer.writerow([study, scope, host, condition, metric, unit, center,
                         *stats, path.relative_to(ROOT).as_posix()])

    palette_costs(emit)
    desktop_costs(emit, exports)
    tab_costs(emit)
    authoring_costs(emit)
    native_launches(emit)

    path = HERE / "expansion-ms.csv"
    prior = series(path)[()]
    for host in (*HOSTS, "finder"):
        emit("finder-reference", "guest", host, "original", "visible", "ms",
             distribution([float(r[f"{host}_{i}"]) for i in (1, 2) for r in prior], 20), path)

    path = HERE / "raw/visible.csv"
    groups = series(path, "series", "variant")
    for variant in ("rune-before", "rune-both", "gpui"):
        values = [int(r["visible_us"]) for b in "AB" for r in groups[b, variant]]
        emit("folder-fixes", "guest", variant.split("-")[0], variant, "visible", "us",
             distribution(values, 20), path)

    path = LIVE / "inspection-pairs.csv"
    pairs = read_csv(path.read_text())
    for study in inspection_latency.STUDIES:
        rows = [r for r in pairs if r["study"] == study and int(r["sample"])]
        for host in HOSTS:
            for build in ("before", "after"):
                emit(study, "guest", host, build, "visible", "us",
                     distribution([int(r[f"{build}_{host}_visible_us"]) for r in rows], 10), path)

        for build in ("before", "after"):
            values = [int(r[f"{build}_gap_us"]) for r in rows]
            emit(study, "guest", "paired", build, "gpui_minus_rune_visible", "us",
                 distribution(values, 10, signed=True), path)

    path = LIVE / "presentation-release.csv"
    for row in read_csv(path.read_text()):
        metric = row["metric"]
        unit = "us" if metric.endswith("_us") else "count"
        emit("grant", "guest", row["host"], row["arm"], metric.removesuffix("_us"), unit,
             [row[k] for k in ("n", "minimum", "median", "p95", "maximum")], path)

    for study in ("first-pixel", "first-pixel-active"):
        path = LIVE / f"{study}.csv"
        for row in read_csv(path.read_text()):
            arm = row["arm"]
            if arm == "rune_minus_gpui":
                host = "paired"
            else:
                host = "gpui" if arm.startswith("gpui") else "rune"
            emit(study, "guest", host, arm, f"{row['scope']}_{row['metric']}", "us",
                 [row[k] for k in ("n", "min_us", "median_us", "p95_us", "max_us")], path)

    path = HERE / "raw/inbox-hosts.csv"
    groups = series(path, "renderer", "build", "batch", warm=5)
    for host in HOSTS:
        for build in ("Base", "Current"):
            for side in ("left", "right"):
                values = [int(r[f"{side}_us"]) for b in "ab" for r in groups[host, build, b]]
                emit("inbox-update", "within-host", host, build, side, "us",
                     distribution(values, 10), path)

        path_frames = HERE / f"frames/raw/{host}.csv"
        frames = read_csv(path_frames.read_text())
        for case in sorted({r["case"] for r in frames}):
            values = [float(r["total_ms"]) for r in frames
                      if r["case"] == case and int(r["sample"])]
            emit("inbox-frame", "within-host", host, case, "total", "ms",
                 distribution(values, 30), path_frames)

        for name, rows in [
            ("capture-original", read_csv(exports["capture-original"])),
            ("capture-hosts", read_csv((LIVE / "capture-hosts.csv").read_text())),
        ]:
            for run in sorted({r["run"] for r in rows}):
                for metric in ("capture", "replay"):
                    values = [int(r[f"{metric}_ns"]) for r in rows
                              if r["host"].lower() == host and r["run"] == run]
                    source = LIVE / f"{name}.csv" if name == "capture-hosts" else HERE / "tables/capture-original.csv"
                    emit("capture", "headless", host, run, metric, "ns",
                         distribution(values, 30, nearest=True), source, "nearest-rank p50")

        rows = read_csv(exports[f"save-{host}"])
        for inspection in ("true", "false"):
            if host == "gpui":
                values = [int(r["key_to_dirty_us"]) * 1000 for r in rows
                          if r["phase"] == "sample" and r["agent"] == inspection]
            else:
                values = [int(r["key_to_dirty_frame_ns"]) for r in rows if r["inspection"] == inspection]
            emit("editor", "within-host", host, f"inspection-{inspection}", "key_to_dirty",
                 "ns", distribution(values, 16), HERE / f"tables/save-{host}.csv")

    for version in ("initial", "final"):
        rows = read_csv(exports["incremental-gpui"])
        for build in ("baseline", "incremental"):
            group = [r for r in rows if r["series"] == version and r["build"] == build]
            for metric, start, end in [("save_to_observation", None, "frame_us"),
                                       ("event_to_start", "event_us", "start_us"),
                                       ("reload", "start_us", "end_us")]:
                values = [int(r[end]) - (int(r[start]) if start else 0) for r in group]
                emit(f"reload-{version}", "within-host", "gpui", build, metric, "us",
                     distribution(values, 8), HERE / "tables/incremental-gpui.csv")

    rows = read_csv(exports["incremental-rune"])
    if [(r["run"], int(r["sample"])) for r in rows] != [
        (run, i) for run in ("before-1", "after-1", "after-2", "before-2") for i in range(1, 9)
    ]:
        raise ValueError("incomplete Rune reload order")
    for build in ("before", "after"):
        group = [r for r in rows if r["run"].startswith(build)]
        for metric, start in [("save_to_frame", None), ("watcher_frame", "frame_start_ns")]:
            values = [int(r["frame_end_ns"]) - (int(r[start]) if start else 0) for r in group]
            emit("reload-final", "within-host", "rune", build, metric, "ns",
                 distribution(values, 16), HERE / "tables/incremental-rune.csv")

    path = LIVE / "selection-costs.csv"
    rows = read_csv(path.read_text())
    owners = ("explorer#files", "inbox")
    order = ("before", "after", "after", "before")
    if [(int(r["order"]), r["build"], r["owner"], int(r["sample"])) for r in rows] != [
        (i, build, owner, sample) for i, build in enumerate(order, 1)
        for owner in owners for sample in range(32)
    ]:
        raise ValueError("incomplete selection runs or unexpected sample order")
    for owner in owners:
        for build in ("before", "after"):
            group = [r for r in rows if r["owner"] == owner and r["build"] == build]
            for metric in ("update", "query", "explain"):
                emit("selection", "core", "shared", f"{owner}-{build}", metric, "ns",
                     distribution([int(r[f"{metric}_ns"]) for r in group], 64), path)

    path = HERE / "raw/authoring/files-size-v1.json"
    control = json.loads(path.read_text())
    if control["warmup_pairs"] != 2:
        raise ValueError("unexpected Files warmup count")
    reloads, sends = files_authoring.samples(control)
    for metric, groups in (("reload", reloads), ("width_messages_total", sends)):
        for arm, values in groups.items():
            emit("files-controls", "core", "shared", arm, metric, "ns",
                 distribution(values, 32), path)
        delta = [b - a for a, b in zip(groups["ordinary"], groups["declarative"], strict=True)]
        emit("files-controls", "core", "shared", "declarative-minus-ordinary", metric, "ns",
             distribution(delta, 32, signed=True), path)

    path = LIVE / "shell-reload.csv"
    rows = read_csv(path.read_text())
    for arm in ("full", "shell"):
        group = [r for r in rows if r["arm"] == arm]
        if [int(r["pair"]) for r in group] != list(range(18)):
            raise ValueError("incomplete release reload pairs")
        emit("reload-release", "core", "shared", arm, "total", "ns",
             distribution([int(r["total_ns"]) for r in group[2:]], 16), path)

    for run, suffix in (("initial", ""), ("repeat", "-repeat"), ("guarded", "-guarded")):
        path = LIVE / f"module-reload-inbox{suffix}-v1.csv"
        rows = read_csv(path.read_text())
        if [(int(r["pair"]), r["phase"], r["first"]) for r in rows] != [
            (i, "warmup" if i < 4 else "sample", "full" if i % 4 in (0, 3) else "module")
            for i in range(20)
        ]:
            raise ValueError(f"unexpected module reload order in {path.name}")
        group = rows[4:]
        prepare = [int(r["prepare_ns"]) for r in group]
        apply = [int(r["apply_ns"]) for r in group]
        for arm, metric, values in [
            ("full", "total", [int(r["full_ns"]) for r in group]),
            ("module", "prepare", prepare),
            ("module", "apply", apply),
            ("module", "total", [p + a for p, a in zip(prepare, apply, strict=True)]),
        ]:
            emit("module-reload", "core", "shared", f"{run}-{arm}", metric, "ns",
                 distribution(values, 16), path)

    for study, arms, intervals in [
        ("width-first", ("before", "measured", "known"), ((241, 241), (240, 241), (239, 240))),
        ("width-band", ("before", "exact", "band"), ((241, 241), (240, 241), (238, 239), (239, 240))),
    ]:
        path = LIVE / f"{study}-samples.csv"
        rows = read_csv(path.read_text())
        if len(rows) != len(HOSTS) * len(arms) * len(intervals) * 50:
            raise ValueError(f"unexpected resize sample count in {path.name}")
        for host in HOSTS:
            for arm in arms:
                for low, high in intervals:
                    group = [r for r in rows if (r["host"].lower(), r["variant"],
                             int(r["low"]), int(r["high"])) == (host, arm, low, high)]
                    if [(int(r["index"]), int(r["requested"])) for r in group] != [
                        (i, high if i % 2 else low) for i in range(50)
                    ] or any(int(r["two_ns"]) < int(r["first_ns"]) for r in group):
                        raise ValueError(f"unexpected resize series {host} {arm} {low} {high}")
                    for field, unit in (("first_ns", "ns"), ("two_ns", "ns"), ("views", "count")):
                        emit(study, "within-host", host, f"{arm}-{low}-{high}",
                             field.removesuffix("_ns"), unit,
                             distribution([int(r[field]) for r in group], 50), path)

    path = LIVE / "component-discovery-v1.csv"
    rows = read_csv(path.read_text())
    for mods, consumers in [(2, 2), (64, 2), (64, 64), (256, 2), (256, 256)]:
        group = [r for r in rows if (int(r["mods"]), int(r["consumers"])) == (mods, consumers)]
        if [(int(r["batch"]), int(r["repeats"])) for r in group] != [(i, 32) for i in range(32)]:
            raise ValueError(f"incomplete discovery samples for {mods}/{consumers}")
        for mode in ("known", "discover"):
            values = [int(r[f"{mode}_ns"]) / int(r["repeats"]) for r in group]
            emit("component-discovery", "core", "shared", f"{mods}-{consumers}", mode,
                 "ns", distribution(values, 32), path)

    path = HERE / "tables/module-watch.csv"
    rows = read_csv(exports["module-watch"])
    for host in HOSTS:
        for mode in ("full", "mod"):
            for phase in ("apply", "undo"):
                group = [r for r in rows if (r["host"], r["mode"], r["phase"]) == (host, mode, phase)]
                for metric in ("event", "start", "frame", "event_to_start", "start_to_frame"):
                    values = [int(r[metric + "_ns"]) for r in group]
                    emit("module-watch", "within-host", host, f"{mode}-{phase}", metric,
                         "ns", distribution(values, 4), path)
    return out.getvalue()
