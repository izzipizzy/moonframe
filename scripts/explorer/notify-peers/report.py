"""Validate same-process two-window receipts, then derive paired counts."""
import csv
import io
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/notify-peers"
NAMES = ("shell", "inbox")
WIDTH = (660, 420)
ROUTE = [(0, "open"), (0, "send"), (0, "send"), (1, "send"), (1, "send"),
         (1, "provider"), (0, "send"), (0, "provider"), (1, "send"), (1, "close"),
         (0, "open"), (0, "send")]
COLORS = (0xff00ff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff)


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def load(name):
    return [json.loads(line) for line in (RAW/name).read_text().splitlines()]

def join(raw):
    by_id = {}
    clicks = []
    require(len(raw["metal"]) == raw["lines"], "lost log record")
    for kind, n, t, a, b in raw["metal"]:
        if kind in ("down", "up"):
            clicks.append((kind, n, t, a, b))
            continue
        item = by_id.setdefault(n, {})
        require(kind not in item, ("duplicate", kind, n))
        item[kind] = (t, a, b)
    frames = []
    require(sorted(by_id) == list(range(1, len(by_id)+1)), "drawable sequence")
    for n, item in by_id.items():
        require(set(item) == {"acquire", "request", "size", "commit", "direct", "complete", "shown"},
                ("incomplete drawable", n))
        start, drawable, fmt = item["acquire"]
        at, entry, returned = item["commit"]
        size, width, height = item["size"]
        done, status, rgb = item["complete"]
        require(raw["start"] < start <= item["request"][0] <= entry <= size <= at <= returned,
                ("submission", n))
        require(width in (1320, 840) and height > 0 and fmt == 80, ("texture", n))
        require(item["shown"][1] == drawable and item["shown"][2] == 0, "presentation clock")
        require(at <= done < raw["stop"] and status == 4, ("completion", n))
        frames.append((at, WIDTH.index(width//2), rgb, done))
    return sorted(frames), clicks


def check_windows(rows, ids, opened):
    require(len(rows) == 1 + opened, "window count")
    require({v[1] for v in rows} == set(WIDTH[:len(rows)]), "window size")
    for wid, width, x, y in rows:
        require(ids[WIDTH.index(width)] == wid, "window identity")


def decode(raw):
    arm, block = raw["arm"], raw["block"]
    traced = arm == "after"
    require(raw.get("alive") and not raw["warnings"] and raw["exit"] == -15, "health")
    require(raw["timebase"] == [125, 3], "timebase")
    require(raw["reads"] and all(r[:2] == [5, 0] for r in raw["reads"]), "Luau read")
    # Mach ticks / 24 and Core Animation seconds * 1e6 share the guest uptime epoch.
    for read in raw["reads"]:
        require(all(abs(read[tick]/24 - read[ca]/1000) < 2 for tick, ca in ((6, 7), (13, 12))),
                "clock disagreement")
    require(len(raw["notify"]) == raw["notify_lines"], "notification count")
    require(all((flag, count) in ((0, 1), (1, 2)) for off, flag, count in raw["notify"]),
            "notification target")
    require(len(raw["worker"]) == 2 and len({w[1] for w in raw["worker"]}) == 1, "worker")
    require(len(raw["events"]) == len(ROUTE), "click count")
    require([i for i, _, _ in raw["focus"]] == [0, 1, 0, 1, 0, 1, 0, 0], "focus order")
    require(all(ok == [1] and rows[0][1] == WIDTH[i] for i, ok, rows in raw["focus"]), "AX raise")
    frames, clicks = join(raw)
    require(len(clicks) == 2*len(ROUTE), "receipt count")
    ids = [raw["events"][0]["post"][0], raw["events"][3]["post"][0]]
    require(ids[0] != ids[1], "distinct windows")
    events = []
    previous = raw["start"]
    boundary = 0
    counter = delta = 0
    for seq, (e, (which, kind)) in enumerate(zip(raw["events"], ROUTE), 1):
        lane = ("open", "send", "provider", "close").index(kind)
        require([e["seq"], e["which"], e["lane"]] == [seq, which, lane], "action")
        check_windows(e["windows"], ids, kind != "open")
        check_windows(e["after"], ids, kind != "close")
        wid, post, posted = e["post"]
        require(ids[which] == wid == e["windows"][0][0], "post target")
        if kind in ("provider", "send"):
            require(e["windows"] == e["after"] and
                    sorted(w[2] for w in e["windows"]) == [70, 770], "stable separated windows")
        down, up = clicks[seq*2-2:seq*2]
        for expected, (k, tag, at, target, key) in (("down", down), ("up", up)):
            require((k, tag, target, key) == (expected, 100+seq, wid, 1), "key window receipt")
        end = e["end"]
        require(previous < post <= down[2] < up[2] < end and post < posted < end, "click clock")
        require(end-posted >= 500000*24 and end <= raw["stop"], "interval")
        previous = end
        start, stop = e["log_from"], e["log_to"]
        require(boundary <= start < stop, "log order")
        boundary = stop
        targets = [(flag, count) for off, flag, count in raw["notify"] if start <= off < stop]
        clean = kind == "send" and which == 0
        if traced:
            if clean:
                require(targets == [(0, 1)], "sibling wake")
            else:
                require(targets and set(targets) == {(1, 2)}, "broadcast")
        else:
            require(not raw["notify"], "unexpected baseline trace")

        prior = COLORS[(counter + delta) % len(COLORS)]
        earliest = down[2]
        if kind == "provider":
            parent, child, req, reply, sent, ready, written = raw["worker"][delta]
            delta += 1
            require(parent == raw["pid"] != child and req == {"from": NAMES[which], "message": {"n": counter}}
                    and reply == {"add": delta}, "provider origin or data")
            require(down[2] <= sent*24 <= ready*24 <= written*24 < end and ready-sent >= 65000,
                    "provider order")
            earliest = ready*24
        elif kind == "send":
            counter += 1
        color = COLORS[(counter + delta) % len(COLORS)]
        active = [f for f in frames if post <= f[0] < end]
        counts, changes = [], []
        for owner in (0, 1):
            path = [f for f in active if f[1] == owner]
            require(path and path[-1][2] == color, ("missing result", seq, owner))
            if kind != "open" or owner == 0:
                require(next(f[2] for f in reversed(frames) if f[0] < post and f[1] == owner) == prior,
                        "prior color")
            latest = prior
            updates = 0
            for at, _, value, done in path:
                require(done < end, "late readback")
                if latest != value:
                    require(value == color and earliest <= at, "out of order color")
                    latest = value
                    updates += 1
            require(updates == int(color != prior), "color transitions")
            counts.append(len(path))
            changes.append(updates)
        events.append(dict(block=block, arm=arm, seq=seq, source=NAMES[which], kind=kind,
                           main_updates=changes[0], peer_updates=changes[1], commits=len(active),
                           late=sum(t-posted >= 250000*24 for t, *_ in active),
                           main_only_skipped=targets.count((0, 1)) if traced else None,
                           broadcasts=targets.count((1, 2)) if traced else None,
                           main_commits=counts[0], peer_commits=counts[1], rgb=f"{color:06x}"))
    skipped = sum(not flag for _, flag, count in raw["notify"])
    require(skipped == sum(e["main_only_skipped"] or 0 for e in events), "off-click skip")
    last = frames[-1][0]
    require(raw["stop"]-posted >= 1300000*24, "short tail")
    require(all(rgb == color for at, _, rgb, _ in frames if at >= end), "post-result regression")
    trial = dict(block=block, arm=arm, pid=raw["pid"], clicks=len(events), commits=len(frames),
                 late=sum(t-posted >= 500000*24 for t, *_ in frames),
                 main_only_skipped=skipped if traced else None,
                 broadcasts=len(raw["notify"])-skipped if traced else None,
                 views=len(raw["reads"]), quiet_us=(raw["stop"]-last)//24)
    return trial, events

def campaign():
    rows = load("first.jsonl")
    require([(r["block"], r["arm"]) for r in rows] ==
            [(0, "before"), (0, "after"), (1, "after"), (1, "before")], "pairing")
    require(len(set(r["pid"] for r in rows)) == len(rows), "processes")
    require(all(a["stop"] < b["start"] for a, b in zip(rows, rows[1:])), "launch overlap")
    pairs = [decode(r) for r in rows]
    return [trial for trial, _ in pairs], [e for _, events in pairs for e in events]


def table(rows):
    text = io.StringIO()
    out = csv.DictWriter(text, fieldnames=list(rows[0]), lineterminator="\n")
    out.writeheader()
    out.writerows(rows)
    return text.getvalue()


if __name__ == "__main__":
    if sys.argv[1:] not in (["--csv"], ["--events"]):
        raise SystemExit("choose --csv for trials or --events for clicks")
    print(table(campaign()[int(sys.argv[1] == "--events")]), end="")

