"""Match input, stopped-link restart and the first changed drawable, µs."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
RAW = ROOT / "raw/input-restart"
driver = runpy.run_path(str(HERE / "restart.py"))
pacing = runpy.run_path(str(ROOT / "input-pacing/boundaries.py"))
submit = runpy.run_path(str(ROOT / "frame-submit/report.py"))
require, manifest = submit["require"], submit["manifest"]
BATCHES = {"pilot": [-1], "blocks-a": range(3), "blocks-b": range(3, 6)}
PAIRS = (("rune-gate-short", "rune-trace-short"), ("rune-skip-short", "rune-trace-short"),
         ("rune-gate-long", "rune-trace-long"), ("rune-trace-short", "rune-trace-long"),
         ("rune-trace-short", "gpui-trace-short"))


def read(name):
    return [json.loads(line) for line in (RAW / (name + ".jsonl")).read_text().splitlines()]


def verify():
    guest = manifest(RAW / "guest.sha256")
    previous = manifest(RAW.parent / "input-pacing/guest.sha256")
    for name, digest in previous.items():
        if not name.endswith(".jsonl") and name not in ("Route.dylib", "match.py", "routed.py", "pixel"):
            require(guest[name] == digest, name)
    prior = manifest(RAW.parent / "frame-submit/guest.sha256")
    require(guest["Submit.m"] == prior["Submit.m"], "stripe probe")
    require(guest["capture.py"] == prior["capture.py"], "driver")
    require(submit["measured_digest"]((ROOT / "frame-submit/submit.py").read_bytes()) == prior["submit.py"],
            "guarded observer")
    for file in (HERE / "restart.py", ROOT / "frame-submit/submit.py", ROOT / "frame-submit/Submit.m",
                 ROOT / "input-route/Match.m", ROOT / "input-pacing/pacing.py",
                 *(RAW / (b + ".jsonl") for b in BATCHES)):
        require(hashlib.sha256(file.read_bytes()).hexdigest() == guest[file.name], file.name)
    host = manifest(RAW / "host.sha256")
    for name in ("../../frame-delivery/load.py", *(b + "-load.jsonl" for b in BATCHES)):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == host[name], name)
    return guest


def linked(row):
    m, detail = pacing["boundaries"](row)
    p = row["post"]
    down, up = row["receipts"][:2]
    sent = p + m["dispatch"]
    index, tag, item = submit["match"](row)
    commit = item["commit"][0]
    callback = row["samples"][index][7]
    require(row["frames"][index][0] == p + m["first"] and
            p + m["first_callback"] == callback, "wrong first change")
    require(sent + m["shell_settle"] <= commit and
            sent <= item["request"][0] <= commit <= item["direct"][0] <= callback, "command order")
    after_down, after_up = row["samples"][index][-2:]
    require(after_up - after_down >= row["dwell"], "short gesture")
    m.update(post_gap=after_up - after_down, commit=commit - p, present_call=item["direct"][0] - p,
             complete=item["complete"][0] - p, dispatch_to_commit=commit - sent,
             up_return_to_commit=commit - up[8], up_return_to_callback=callback - up[8],
             commit_to_callback=callback - commit)
    detail.update(tag=tag, prior_sample_tag=submit["decode"](row["tags"][index - 1]),
                  drawable=item["acquire"][1], handler_us=item.get("shown", [None])[0],
                  presented_us=item.get("shown", [None] * 3)[2])
    require(tag == detail["prior_sample_tag"] + 1, "nonconsecutive changed tag")
    detail["capture_label_gap"] = row["frames"][index][0] - row["frames"][index - 1][0]
    m["up_return_to_label"] = p + m["first"] - up[8]
    return m, detail


def spacing(row, m, detail):
    # Adjacent software commits, separate from delivery of their captured samples.
    periods = {(a, b) for k, _, a, b in row["route"] if k == "period"}
    require(len(periods) == 1, "unknown or varying period")
    numerator, denominator = periods.pop()
    require(min(numerator, denominator) > 0, "invalid period")
    period = numerator * 1000000 / denominator
    detail["period_us"] = round(period, 3)
    items = submit["drawables"](row)
    n = detail["tag"]
    prev, changed = items[n - 1], items[n]
    old, current = prev["commit"][0], changed["commit"][0]
    require(detail["prior_tag"] == n - 1 and old < current, "different prior commit")
    m["commit_gap"] = current - old
    m["present_call_gap"] = changed["direct"][0] - prev["direct"][0]
    detail["under_period"] = int(m["commit_gap"] < period)
    detail["decline_undercut"] = int("declined" in detail and detail["under_period"])
    detail["prior_presented_us"] = prev.get("shown", [None] * 3)[2]
    detail["presented_gap"] = None
    if detail["prior_presented_us"] and detail["presented_us"]:
        detail["presented_gap"] = detail["presented_us"] - detail["prior_presented_us"]
    if n + 1 in items:
        m["next_commit_gap"] = items[n + 1]["commit"][0] - current
        require(m["next_commit_gap"] > 0, "reversed subsequent commit")
    first_old = next(i for i, value in enumerate(row["tags"]) if submit["decode"](value) == n - 1)
    m["first_label_gap"] = row["post"] + m["first"] - row["frames"][first_old][0]


def restart(row):
    m, detail = linked(row)
    if row["arm"] == "gpui-parallel":
        return m, detail
    events, p = row["route"], row["post"]
    down, up = row["receipts"][:2]
    sent = p + m["dispatch"]
    commits = sorted((t, n) for kind, n, t, a, b in row["metal"] if kind == "commit")
    transitions = sorted((end, k, t) for k, t, end, status in events if k in ("start", "stop") and not status)
    attempts = sorted((t, last, stopped) for k, t, last, stopped in events if k == "attempt")
    declined = [t for k, t, a, b in events if k == "declined"]
    armed = [t for k, t, a, b in events if k == "armed"]
    gated = row["mode"] == "gate"
    require(len(armed) == int(gated) and len(declined) <= int(gated), "unexpected intervention")
    if armed:
        require(up[5] <= armed[0] <= up[8], "arm order")
    for t, last, stopped in attempts:
        # The probe reads the timestamp set immediately after forwarding the most recent commit.
        prior = [(at, n) for at, n in commits if at < t]
        require(last == (prior[-1][0] if prior else 0), "last Metal commit")
        history = [(e, k) for e, k, _ in transitions if e <= t]
        require(stopped == int(bool(history) and history[-1][1] == "stop"), "link state")
        require((t in declined) != any(k == "start" and at == t for _, k, at in transitions),
                "ambiguous start result")
    after = [(t, last, stopped) for t, last, stopped in attempts if t >= up[8]]
    preceding = [(t, n) for t, n in commits if t < up[5]]
    before = [(end, k) for end, k, _ in transitions if end <= up[5]]
    if before:
        detail["at_up"] = before[-1][1]
    require(preceding, "no prior drawable")
    previous, tag = preceding[-1]
    m["prior_commit_age"] = up[5] - previous
    detail.update(prior_tag=tag, down_commit=int(down[5] <= previous < up[5]))
    if after:
        t, last, stopped = after[0]
        stop = max((end for end, k, _ in transitions if end <= t and k == "stop"), default=None)
        require(t < sent and last == previous, "restart outside input interval")
        require(not stopped or stop is not None, "missing stop")
        if stopped and last and t - last < 25000:
            require(down[5] <= last <= stop <= up[5], "missing down commit or stop")
        eligible = bool(stopped and last and 0 <= t - last < 25000)
        detail.update(attempt=t - p, attempt_age=t - last, stopped=stopped, eligible=int(eligible),
                      attempt_tag=next(n for at, n in commits if at == last))
        if stop is not None:
            detail["stop"] = stop - p
        if gated:
            require(declined == ([t] if eligible and t < armed[0] + 60000 else []), "gate rule")
    if declined:
        t = declined[0]
        require(after and t == after[0][0] and armed[0] <= t < sent, "decline order")
        resumed = next(at for _, k, at in transitions if k == "start" and at > t)
        detail.update(declined=t - p, resumed=resumed - p)
        require(m["commit"] <= detail["resumed"], "restarted before tagged commit")
    detail["tick_before_send"] = int(m["tick_to_dispatch"] > 0)
    send_wall = next(t for t, stage, scope in row["marks"] if (stage, scope) == ("send", "shell"))
    local_send = send_wall - up[6] + (up[5] + up[7]) / 2
    require((local_send > p + detail["tick"]) == bool(detail["tick_before_send"]), "tick order")
    spacing(row, m, detail)
    # The earlier tag was decoded in the unchanged buffer directly before the change.
    detail["observed_prior"] = int(detail["prior_sample_tag"] == tag)
    return m, detail


def validate(rows, blocks, hashes):
    expected = [(b, label) for b in blocks for label in driver["order"](b)]
    require(len(rows) == len(expected), "trial count")
    previous = 0
    for row, (b, label) in zip(rows, expected):
        renderer, mode, dwell = label.split("-")
        host = renderer + "-parallel"
        require(row["host"] == row["arm"] == host and row["sha256"] == hashes[host], "host")
        require(row["block"] == b and row["mode"] == mode and row["dwell"] == driver["HOLDS"][dwell]
                and row["delay_ms"] == driver["SETTLE_MS"] and row["hook"] and row["stripe"], "condition")
        require(previous < row["start"][0] and "failure" not in row, "overlap or failure")
        previous = row["end"][2]
        m, detail = restart(row)
        yield dict(block=b, condition=label, pid=row["pid"]), m, detail


def trials():
    hashes = verify()
    pids = set()
    for batch, blocks in BATCHES.items():
        submit["frame"]["load_window"](read(batch + "-load"))
        for meta, m, detail in validate(read(batch), blocks, hashes):
            require(meta["pid"] not in pids, "duplicate PID")
            pids.add(meta["pid"])
            yield meta, m, detail


def groups():
    data = {}
    for meta, m, detail in trials():
        if meta["block"] >= 0:
            data.setdefault(meta["condition"], {})[meta["block"]] = m
    yield from data.items()
    for left, right in PAIRS:
        yield left + "-minus-" + right, {
            b: {k: v - data[right][b][k] for k, v in m.items() if k in data[right][b]}
            for b, m in data[left].items()}


def campaign():
    for label, samples in groups():
        for key in dict.fromkeys(k for m in samples.values() for k in m):
            values = [m[key] for m in samples.values() if key in m]
            yield [label, key, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def routes():
    rows = [dict(meta, **m, **detail) for meta, m, detail in trials()]
    fields = list(dict.fromkeys(k for row in rows for k in row))
    yield fields
    for row in rows:
        yield [row.get(k) for k in fields]


def matched():
    """Pairs where both attempts actually had a recent commit and a stopped link."""
    yield ["comparison", "blocks", "metric", "n", "min", "median", "max", "negative"]
    cells = {}
    for meta, m, detail in trials():
        if meta["block"] >= 0 and detail.get("eligible"):
            cells.setdefault(meta["condition"], {})[meta["block"]] = m
    control = cells["rune-trace-short"]
    for name in ("rune-gate-short", "rune-skip-short"):
        arm = cells[name]
        shared = sorted(arm.keys() & control.keys())
        for key in ("up_return_to_dispatch", "up_return_to_commit", "up_return_to_callback",
                    "up_return_to_label", "dispatch_to_commit", "commit_gap", "next_commit_gap",
                    "first_callback", "first"):
            values = [arm[b][key] - control[b][key] for b in shared]
            yield [name + "-minus-rune-trace-short", " ".join(map(str, shared)), key,
                   len(values), min(values), median(values), max(values), sum(v < 0 for v in values)]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--routes", action="store_true")
    mode.add_argument("--matched", action="store_true")
    mode.add_argument("--load", action="store_true")
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    if args.load:
        verify()
        print(json.dumps({b: submit["frame"]["load_window"](read(b + "-load")) for b in BATCHES}, indent=2))
    elif args.matched:
        writer.writerows(matched())
    elif args.routes:
        writer.writerows(routes())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign())
