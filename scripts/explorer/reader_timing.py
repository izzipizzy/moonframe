"""Match a traversal to its own capture and the preceding display label."""
from collections import defaultdict
import csv
from io import StringIO
from math import isclose, isfinite
from statistics import median

from benchmark_series import HERE, distribution, read_csv

STUDIES = ("reader-alternate", "reader-display", "reader-offset")
COMMON = ("view", "read", "combined", "post_gap", "marker_gap", "total")
CLOCKS = ("post_view", "switch", "post_end", "read_marker", "post_callback", "callback_display")


def matched_clicks(path, study):
    windows = defaultdict(dict)
    for row in read_csv(path.read_text()):
        key = row["host"], int(row["launch"])
        draw = int(row["draw"])
        if draw in windows[key]:
            raise ValueError("duplicate draw")
        windows[key][draw] = row
    if set(windows) != {(host, i) for host in ("gpui", "rune") for i in range(1, 9)}:
        raise ValueError("missing window")
    for (host, launch), rows in sorted(windows.items()):
        if sorted(rows) != list(range(28)):
            raise ValueError("missing draw")
        for start in range(4, 28, 4):
            for i in (start, start+1):
                a, b = sorted((i, i+2), key=lambda n: rows[n]["arm"])
                if (rows[a]["arm"], rows[b]["arm"]) != ("A", "B"):
                    raise ValueError("unmatched readers")
                if rows[a].get("target_ns") != rows[b].get("target_ns"):
                    raise ValueError("different offsets")
                times = []
                for n in (a, b):
                    row = rows[n]
                    if row["phase"] != "warm" or int(row["selected"]) != 1 + i % 2:
                        raise ValueError("wrong selection or phase")
                    post, marker = float(row["post_us"]), float(row["display_us"])
                    last = float(rows[n-1]["display_us"])
                    if not last < post < marker:
                        raise ValueError("unordered labels")
                    t = {k: float(row[k+"_us"]) for k in ("view", "read", "combined")}
                    t.update(post_gap=post-last, marker_gap=marker-last, total=marker-post)
                    if study != "reader-alternate":
                        for k in ("post_view", "switch", "read_marker", "callback_display"):
                            t[k] = float(row[k+"_us"])
                        t["post_end"] = float(row["read_end_us"]) - post
                        t["post_callback"] = float(row["callback_us"]) - post
                        if study == "reader-submit":
                            commit = float(row["commit_us"])
                            t["view_commit"] = commit - float(row["view_start_us"])
                            if not float(row["read_end_us"]) <= commit <= float(row["callback_us"]):
                                raise ValueError("commit outside read and receipt")
                            for name, interval in (
                                ("post_commit", commit - post),
                                ("read_commit", commit - float(row["read_end_us"])),
                                ("commit_marker", marker - commit),
                                ("commit_callback", float(row["callback_us"]) - commit),
                            ):
                                if not isclose(interval, float(row[name + "_us"]), abs_tol=0.001):
                                    raise ValueError(f"inconsistent {name} clock")
                                t[name] = interval
                        if not all(isclose(x, y, abs_tol=0.001) for x, y in (
                            (t["post_end"], t["post_view"] + t["combined"] + t["switch"]),
                            (t["total"], t["post_end"] + t["read_marker"]),
                            (t["post_callback"], t["total"] + t["callback_display"]),
                        )):
                            raise ValueError("inconsistent clock boundaries")
                    if not all(map(isfinite, t.values())):
                        raise ValueError("nonfinite measurement")
                    times.append(t)
                yield (host, launch, a, b, rows[a].get("target_ns", "")), times


def spacing():
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["study", "host", "launch", "a_draw", "b_draw", "target_ns",
                     *(m+"_delta_us" for m in COMMON + CLOCKS)])
    for study in STUDIES:
        for key, (a, b) in matched_clicks(HERE / "raw" / study / "samples.csv", study):
            writer.writerow([study, *key, *(round(b[m]-a[m], 6) if m in a else ""
                                          for m in COMMON + CLOCKS)])
    return out.getvalue()


def timing(emit):
    # The tagged series has extra intervals. Keep the original spacing
    # export frozen so earlier articles can reproduce its exact bytes.
    for study in (*STUDIES[1:], "reader-submit"):
        path = HERE / "raw" / study / "samples.csv"
        cells = defaultdict(lambda: defaultdict(list))
        for (host, launch, _, _, offset), (a, b) in matched_clicks(path, study):
            for m in a:
                for group in ("warm", "offset-" + offset + "ns") if offset else ("warm",):
                    cells[host, group, m][launch].append((a[m], b[m], b[m]-a[m]))
        for (host, group, metric), windows in cells.items():
            size = 12 if group == "warm" else 6
            if any(len(pairs) != size for pairs in windows.values()):
                raise ValueError("unbalanced scheduled offsets")
            for index, arm in enumerate(("baseline", "candidate", "candidate-minus-baseline")):
                values = [median(row[index] for row in pairs) for pairs in windows.values()]
                emit(study, "guest", host, arm+"-"+group, metric, "us",
                     distribution(values, 8, signed=True), path)
