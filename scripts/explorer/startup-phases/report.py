"""Validate matched startup captures and emit distributions in microseconds or counts."""
import csv
import hashlib
import itertools
import json
from pathlib import Path
from statistics import median
import sys

RAW = Path(__file__).resolve().parents[1] / "raw/startup-phases"
ARMS = ("gpui", "rune", "defer")
ORDER = list(itertools.chain.from_iterable(itertools.permutations(ARMS)))
WORK = "workspace reload style_words sources catalogue scopes scopes_demos shell mods_instances settle_report loaded"
GPUI = f"main launch dock platform run callback kit menus backends {WORK} providers bounds window content root"
RUNE = f"main launch backends {WORK} icons state configured dock app run setup watch setup_end"


def require(ok, context):
    if not ok:
        raise ValueError(context)


def phases(row):
    gpui = row["arm"] == "gpui"
    anchors = [row[k] for k in ("start", "spawned", "callback")]
    if not row["click"]:
        anchors.extend([row["idle"], row["end"]])
    require(all(a <= c for a, _, c in anchors), "reversed clock read")
    require(all(a[2] <= b[0] and a[1] <= b[1] for a, b in zip(anchors, anchors[1:])), "anchor order")
    offsets = [wall - (a + c) / 2 for a, wall, c in anchors]
    start, spawned, callback = anchors[:3]
    display, x, y = row["marker"]
    require(x == 640 and 0 < y < 720 and start[0] < display, "preexisting or misplaced marker")
    trace = row["marks"]
    renderer = "gpui" if gpui else "rune"
    build = next(t for t, stage, host in trace if stage == "build" and host == renderer)
    built = next(t for t, stage, host in trace if stage == "built" and host == renderer)
    submitted = [t for t, stage, host in trace if stage == "submitted" and host == renderer]
    require(bool(submitted) != gpui, "unexpected submission coverage")
    labels = (GPUI if gpui else RUNE).split()
    stamps = [(t, key) for t, key in row["startup"] if key != "ready"]
    require([key for _, key in stamps] == labels, stamps)
    stamps = [(start[1], "start")] + stamps + [(build, "build"), (built, "built")]
    require(all(a <= b for (a, _), (b, _) in zip(stamps, stamps[1:])), "startup order")
    result = {k + "_to_" + v: b - a for (a, k), (b, v) in zip(stamps, stamps[1:])}
    at = {key: t for t, key in stamps}
    result.update(spawn=spawned[1] - start[1], prebuild=build - start[1],
                  workspace=at["loaded"] - at["workspace"],
                  marker=display - start[0], residual=display - start[0] - (built - start[1]),
                  drift=max(offsets) - min(offsets), bracket=max(c - a for a, _, c in anchors))
    require(result["residual"] > 0, "marker precedes first build")
    if submitted:
        ready = [t for t, k in row["startup"] if k == "ready"]
        if ready:
            result["ready"] = ready[0] - start[1]
        result["submit"] = submitted[0] - start[1]
    if row["click"]:
        posted, changed = row["response"]
        require(callback[0] <= posted < changed and changed > display, "invalid click timing")
        send = [t for t, k, owner in trace if k == "send" and owner == "shell"]
        settled = [t for t, k, owner in trace if k == "settled" and owner == "shell"]
        require(len(send) == len(settled) == 1 and send[0] <= settled[0], "Luau receipt")
        result["post_to_send"] = send[0] - start[1] - (posted - start[0])
        result["send_to_settle"] = settled[0] - send[0]
        # The first build and submission after the update have no color tag.
        # These are ordering boundaries, not proof of the contents of a frame.
        next_built = next(t for t, k, host in trace
                          if k == "built" and host == renderer and t >= settled[0])
        offset = start[1] - start[0]
        result["post_to_next_built"] = next_built - offset - posted
        require(0 <= result["post_to_next_built"] <= changed - posted, "build outside click")
        if submitted:
            first = next(t for t in submitted if t >= next_built)
            result["next_built_to_submit"] = first - next_built
            result["next_submit_to_change"] = changed + offset - first
            require(result["next_submit_to_change"] >= 0, "green before submission")
        result.update(post=posted - start[0], post_to_change=changed - posted,
                      launch_to_change=changed - start[0])
    else:
        idle, end = anchors[-2:]
        require(idle[0] > display and end[0] - idle[0] >= 1_000_000, "idle interval")
        result["idle_interval"] = end[0] - idle[0]
        result["idle_builds"] = sum(idle[1] <= t < end[1] and stage == "build" for t, stage, _ in trace)
        if submitted:
            result["idle_submits"] = sum(idle[1] <= t < end[1] for t in submitted)
        for key in ("interrupt", "package", "user", "system"):
            a, b = row[key]
            require(b >= a, key)
            result["idle_" + key] = (b - a) / 1000 if key in ("user", "system") else b - a
        result["idle_cpu"] = result["idle_user"] + result["idle_system"]
    return result


def records(file, order, click):
    hashes = {f: digest for digest, f in (line.split() for line in
              (RAW / "stage.sha256").read_text().splitlines())}
    rows = [json.loads(line) for line in (RAW / file).read_text().splitlines()]
    require([r["arm"] for r in rows] == list(order), file)
    require(len(set(r["pid"] for r in rows)) == len(rows), "duplicate PID")
    for a, b in zip(rows, rows[1:]):
        previous = a["response"][1] if click else a["end"][2]
        require(previous < b["start"][0], "overlapping trials")
    for row in rows:
        host = "gpui" if row["arm"] == "gpui" else "rune"
        require(row["sha256"] == hashes[host], "binary changed")
        require(row["click"] == click and "failure" not in row, "incomplete record")
        yield row["arm"], phases(row)


def distributions(file, order, click=False):
    rows = list(records(file, order, click))
    arms = list(dict.fromkeys(order))
    grouped = {arm: [data for key, data in rows if key == arm] for arm in arms}
    for arm, series in list(grouped.items()):
        if arm == "defer":
            delta = [{metric: new[metric] - old[metric] for metric in old}
                     for old, new in zip(grouped["rune"], series, strict=True)]
            grouped["defer-minus-rune"] = delta
    for arm, series in grouped.items():
        for key in series[0]:
            values = [row[key] for row in series]
            yield [file, arm, key, len(values), min(values), median(values), max(values)]


def campaign():
    local = (RAW / "stage.sha256").read_text()
    require((RAW / "guest.sha256").read_text().startswith(local), "guest checksum mismatch")
    for file in ("launch.py", "minimal.luau", "click.luau"):
        digest = hashlib.sha256(Path(__file__).with_name(file).read_bytes()).hexdigest()
        require(digest in local, file)
    yield from distributions("rune-pilot.jsonl", ARMS[1:])
    yield from distributions("rune-click.jsonl", ARMS[1:], True)
    yield from distributions("rune-ab.jsonl", "rune defer defer rune defer rune rune defer".split())
    yield from distributions("launch.jsonl", ORDER)
    yield from distributions("input.jsonl", ORDER, True)


if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["series", "arm", "metric", "n", "min", "median", "max"])
    writer.writerows(campaign())
