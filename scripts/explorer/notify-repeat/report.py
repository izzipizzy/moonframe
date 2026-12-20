"""Recheck the animation control across two runs of exactly the same guest payload."""
import csv
from hashlib import sha256
from io import StringIO
import json
from pathlib import Path
import runpy
from statistics import median
import sys

KIT = Path(__file__).resolve().parents[1]
ORIGINAL = KIT / "raw/notify"
RAW = KIT / "raw/notify-repeat"
SAME = KIT / "raw/notify-same"
notify = runpy.run_path(str(KIT / "notify/replay.py"))


def launches(folder):
    baseline = (ORIGINAL / "deploy.log").read_text().split()[1]
    if folder == SAME:
        manifest = (ORIGINAL / "payload.sha256").read_text()
        lines = {name: digest for digest, name in (line.split() for line in manifest.splitlines())}
        expected = manifest.replace(lines["gpui"], lines["rune"])
        if (folder / "payload.sha256").read_text() != expected:
            raise ValueError("control must contain the revised executable twice")
        baseline = (folder / "package.log").read_text().split()[0]
    if (folder / "deploy.log").read_text().split()[:2] != ["hosts.tar", baseline]:
        raise ValueError("different payload")
    for start, batch in ((1, "first"), (5, "second")):
        data = (folder / (batch + ".jsonl")).read_bytes()
        if sha256(data).hexdigest() not in (folder / (batch + ".log")).read_text():
            raise ValueError("transfer digest")
        events = iter(map(json.loads, data.splitlines()))
        for n in range(start, start+4):
            pair = {}
            for version in ("before", "after")[::1 if n % 2 else -1]:
                event = next(events)
                if (event["launch"], event["version"], event["first"], event["host"]) != (
                        n, version, "ABBABAAB"[n-1], "rune"):
                    raise ValueError("unexpected launch")
                pair[version] = event
            yield batch, n, pair
        if next(events, None) is not None:
            raise ValueError("extra launch")


def analyze(batch, event):
    # A missing checked_view line prevents a complete reader join. The native
    # observer and Metal receipts have independent identities and timestamps.
    motion = notify["motion"]
    missing = [str(i) for i, (_, logs) in enumerate(event["clicks"], 1) if not logs]
    linked = ""
    if not missing:
        intervals = list(motion["analyze"](event, batch))
        linked = sum(s[5] for s in intervals[1:])
    assert event["complete"] and event["exit_before_stop"] is None and "failure" not in event
    assert event["tagged"] and motion["commands"](event)
    assert len(event["clicks"]) == 27 and len(event["initial"]) == 2
    assert event["speed"] == int(event["launch"] in (1, 2, 7, 8))
    style = (ORIGINAL / "payload.sha256").read_text().split("  app/style.luau")[0].split()[-1]
    assert event["style"] == (style if event["speed"] else
                              "b151d4c702bb2d166f9c9a6f0ce1ccb52692362ee8b03460d03c7a02cda83b55")
    num, den = event["ready"][:2]
    assert num > 0 and den > 0
    traces = list(event["initial"])
    prev, last = event["visible"], event["marker_clock"][2]
    for i, (receipt, logs) in enumerate(event["clicks"], 1):
        lo, _, post, posted, display, color, witness, _, end = receipt
        assert last < lo <= post <= posted <= witness <= end
        assert display > max(prev, post) and color == 1 + i%2
        if i >= 4:
            assert (post-prev)*num >= motion["target_ns"](event["launch"], i)*den
        if logs:
            log, = logs
            assert log[0:3] == [1397, 0, i] and log[4:6] == [96, color]
            assert post < log[8] <= log[11] < witness
            traces.append(log)
        prev, last = display, end
    assert traces == event["all"]
    commits = [t for k, _, t, *_ in event["metal"] if k == "commit"]
    assert commits == sorted(commits)
    stop = event["stop_us"]*1000*den//num
    assert (stop-witness)*num >= 1_200_000_000*den
    tail = [t-witness for t in commits if witness < t < stop]
    clicks = [r for r, logs in event["clicks"]]
    ticks = [t for t in commits if clicks[2][2] <= t < clicks[-1][2]]
    gaps = [(b-a)*num/(1000*den) for a, b in zip(ticks, ticks[1:])]
    spans = [(a[6], b[2]) for a,b in zip(clicks[2:], clicks[3:])]
    offsets = [[t-a for t in ticks if a < t < b] for a,b in spans]
    between = sum(map(len, offsets))
    if not missing and between != sum(s[7] for s in intervals[:-1]):
        raise ValueError("interval accounting")
    return dict(speed=event["speed"], clicks=len(clicks), missing=" ".join(missing), linked=linked,
                between=between, final=len(tail), after500=sum(t*num >= 500_000_000*den for t in tail),
                total=len(commits), post_to_post=len(ticks),
                post_span_us=round((clicks[-1][2]-clicks[2][2])*num/(1000*den), 3),
                observed_us=round(sum(b-a for a,b in spans)*num/(1000*den), 3),
                median_gap_us=round(median(gaps), 3), gaps_over_25ms=sum(g>25000 for g in gaps)), spans, offsets


def compare(batch, pair):
    if pair["before"]["ready"][:2] != pair["after"]["ready"][:2]:
        raise ValueError("different Mach timebases")
    data = {k: analyze(batch, event) for k, event in pair.items()}
    # Match each individual interval at the shorter observed duration.
    limits = [min(b-a for a,b in windows)
              for windows in zip(*(v[1] for v in data.values()), strict=True)]
    for version, (row, _, offsets) in data.items():
        row["matched"] = sum(t < limit for limit, times in zip(limits, offsets, strict=True) for t in times)
        yield dict(version=version, **row)


def rebuild(control=False):
    if not __debug__:
        raise ValueError("requires enabled assertions")
    notify["verify_payload"]()
    out = StringIO()
    writer = None
    runs = [("same", SAME)] if control else [("original", ORIGINAL), ("repeat", RAW)]
    for label, folder in runs:
        for batch, n, pair in launches(folder):
            for row in compare(batch, pair):
                fields = dict(run=label, launch=n, **row)
                if writer is None:
                    writer = csv.DictWriter(out, fieldnames=list(fields), lineterminator="\n")
                    writer.writeheader()
                writer.writerow(fields)
    return out.getvalue()


if __name__ == "__main__":
    control = "--same" in sys.argv
    table = rebuild(control)
    path = (SAME if control else RAW) / "windows.csv"
    if "--write" in sys.argv:
        with path.open("x") as destination:
            destination.write(table)
    elif table != path.read_text():
        raise ValueError("window counts changed")
    else:
        print("Verified", path)
