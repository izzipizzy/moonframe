"""Validate nanosecond timing records, keeping display links separate from Metal receipts."""
from collections import defaultdict
import csv
from io import StringIO
import re

DRAWABLES = ("run seq drawable commit_ns complete_ns handler_ns presented_ns status deadline_ns "
             "estimated_ns commit_to_present_us gpu_end_ns")
REFRESH = "run index witness_ns reference_ns target_ns interval_us lead_us"
TARGETS = "run drawable deadline_ns estimated_ns commit_slack_us gpu_slack_us"
RUNS = "run detached refreshes deadlines acquired commits completed zero missing positive"
EVENT = re.compile(r"hardware ([a-z]+) (\d+) (\d+) (\d+) (\d+)")


def table(fields, rows):
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(fields.split())
    for row in rows:
        assert len(row) == len(fields.split())
        writer.writerow(row)
    return out.getvalue()


def one(group):
    item, = group
    return item


def classify(commit, shown, detached):
    if shown is None:
        return "missing", ""
    witness, _, presented = shown
    assert witness >= commit
    if presented == 0:
        return "zero", ""
    # A detached layer has no display association. A positive report there
    # invalidates it as a negative control, even if the host time looks plausible.
    assert not detached and commit <= presented <= witness
    return "positive", (presented - commit)/1000


def parse(name, text, detached=True):
    info = defaultdict(list)
    events = defaultdict(dict)
    for line in text.splitlines():
        match = EVENT.fullmatch(line)
        assert match, "unexpected telemetry"
        kind = match[1]
        seq, tick, a, b = map(int, match.groups()[1:])
        if kind in ("acquire", "request", "commit", "complete", "shown", "direct"):
            assert seq > 0 and tick > 0 and kind not in events[seq]
            events[seq][kind] = (tick, a, b)
        else:
            assert seq == 0 and kind in ("detached", "clock", "refresh", "target", "calibrate")
            info[kind].append((tick, a, b))
    start, num, den = one(info["clock"])
    assert min(start, num, den) > 0
    assert len(info["calibrate"]) == len(events) + 1
    for lo, media, hi in info["calibrate"]:
        assert start <= lo <= hi and max(lo-media, media-hi)*den <= num + 2*den
    refresh = []
    previous = None
    for i, (tick, source, prediction) in enumerate(info["refresh"]):
        current = source*num//den
        target = prediction*num//den
        assert start <= current <= tick and current < target
        delta = ""
        if previous is not None:
            assert target > previous
            delta = (target-previous)/1000
        previous = target
        refresh.append([name, i, tick, current, target, delta, (target-tick)/1000])
    assert refresh
    deadlines = {}
    for ident, deadline, expected in info["target"]:
        assert ident not in deadlines and start < deadline <= expected
        deadlines[ident] = (deadline, expected)
    if detached:
        frames, parent, delegate = one(info["detached"])
        assert not parent and not delegate
        if name.endswith("-link"):
            assert frames == len(deadlines)
        else:
            assert frames == 24 and not deadlines
        if name == "pilot-link":
            # The initial delegate bypassed our public nextDrawable hook.
            assert not events and frames > 0
        else:
            assert frames == len(events)
    else:
        assert not info["detached"] and events
    assert sorted(events) == list(range(1, len(events)+1))
    rows, targets, seen = [], [], set()
    for seq in sorted(events):
        cmd = events[seq]
        acquired, ident, fmt = cmd["acquire"]
        assert ident not in seen and fmt and start <= acquired
        seen.add(ident)
        if not detached or name.startswith("smoke-"):
            direct, did, _ = cmd["direct"]
            assert did == ident and cmd["commit"][0] <= direct
            if name == "smoke-direct":
                assert "request" not in cmd
            if name == "smoke-manual":
                assert "request" in cmd
        elif "direct" in cmd:
            raise ValueError("unexpected direct receipt")
        request, rid, _ = cmd.get("request", (acquired, ident, 0))
        assert "request" in cmd or "direct" in cmd
        commit, returned, _ = cmd["commit"]
        complete, result, gpu = cmd["complete"]
        assert acquired <= request <= commit <= returned and rid == ident
        assert commit <= complete and result == 4
        if gpu:
            assert commit <= gpu <= complete
        shown = cmd.get("shown")
        state, latency = classify(commit, shown, detached)
        witness, sid, stamp = shown if shown else ("", ident, "")
        assert sid == ident
        deadline, expected = deadlines.get(ident, ("", ""))
        if deadline:
            targets.append([name, ident, deadline, expected, (deadline-commit)/1000,
                            (deadline-gpu)/1000 if gpu else ""])
        rows.append([name, seq, ident, commit, complete, witness, stamp, state,
                     deadline, expected, latency, gpu])
    if name == "pilot-link":
        targets = [[name, i, d, e, "", ""] for i, (d, e) in deadlines.items()]
    else:
        assert set(deadlines) <= seen
    summary = [name, int(detached), len(refresh), len(targets), len(events), len(rows),
               len(rows), *(sum(r[7] == state for r in rows) for state in ("zero", "missing", "positive"))]
    return rows, refresh, targets, [summary]


def tables(runs):
    columns = {"drawables": DRAWABLES, "refresh": REFRESH, "targets": TARGETS, "runs": RUNS}
    return {file+".csv": table(fields, [row for run in runs for row in run[index]])
            for index, (file, fields) in enumerate(columns.items())}
