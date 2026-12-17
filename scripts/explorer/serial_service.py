"""Replay a single serial provider, keeping the observed sends and handoffs."""
import csv
from collections import defaultdict
from io import StringIO
from math import isclose, isfinite

from benchmark_series import HERE, paired_values, read_csv

SOURCE = HERE / "drain-arrival/events.csv"
ARMS = ("base", "candidate")
BLOCKS = range(6)
SERVICES = (8, 65)


def replay_window(rows, service_ms):
    # Publication frees the worker for the next job. Holding handoff and
    # publication costs fixed isolates the arithmetic effect of late finishes.
    previous = ideal_previous = None
    for row in rows:
        def duration(name):
            value = float(row[name + "_us"])
            if not isfinite(value) or value < 0:
                raise ValueError(f"invalid {name}")
            return value

        post = duration("actual")
        send = post + duration("post_send")
        finish = post + duration("post_finish")
        published = post + duration("post_publish")
        handoff = duration("handoff")
        service = duration("service")
        target = service_ms * 1000
        wait = max(0, previous - send) if previous is not None else 0
        ideal_wait = max(0, ideal_previous - send) if ideal_previous is not None else 0
        for observed, computed in (
            (duration("queue"), wait),
            (duration("overshoot"), service - target),
            (finish, send + wait + handoff + service),
        ):
            if not isclose(observed, computed, rel_tol=0, abs_tol=0.001):
                raise ValueError("serial worker clocks disagree")
        if published < finish or ideal_wait > wait + 0.001:
            raise ValueError("inconsistent publication")
        ideal_finish = send + ideal_wait + handoff + target
        ideal_previous = ideal_finish + (published - finish)
        previous = published
        yield (wait, ideal_wait, wait - ideal_wait, service - target,
               finish - post, ideal_finish - post, finish - ideal_finish)


def windows(path=SOURCE):
    indexed = defaultdict(dict)
    for row in read_csv(path.read_text()):
        key = int(row["service_ms"]), int(row["block"]), row["arm"]
        seq = int(row["seq"])
        if seq in indexed[key]:
            raise ValueError("duplicate request")
        indexed[key][seq] = row
    if set(indexed) != {(s, b, a) for s in SERVICES for b in BLOCKS for a in ARMS}:
        raise ValueError("incomplete service comparison")
    for key, rows in sorted(indexed.items()):
        if sorted(rows) != list(range(1, 17)):
            raise ValueError("incomplete burst")
        yield key, list(replay_window([rows[n] for n in sorted(rows)], key[0]))


FIELDS = ("queue", "fixed_queue", "inherited", "own", "finish", "fixed_finish", "excess")


def service_table():
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["service_ms", "block", "arm", "seq", *(name + "_us" for name in FIELDS)])
    for key, values in windows():
        for seq, record in enumerate(values, 1):
            writer.writerow([*key, seq, *record])
    return out.getvalue()


def burst_ends(emit):
    """Give each window one vote by averaging the two burst ends."""
    groups = dict(windows())
    for service in SERVICES:
        for index, name in enumerate(FIELDS):
            def end(block, arm):
                events = groups[service, block, arm]
                return (events[7][index] + events[15][index]) / 2

            pairs = [tuple(end(block, arm) for arm in ARMS) for block in BLOCKS]
            paired_values(emit, "drain-arrival-replay", "rune", f"end-{service}ms", name,
                          pairs, HERE / "tables/serial-service.csv", ARMS, scope="offline")
