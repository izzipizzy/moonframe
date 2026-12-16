"""Offline checks for the paired two-window trials."""

import json
from pathlib import Path
from statistics import median
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "presentation"))
from pixel_report import crossing

RAW = ROOT / "raw/desktop-peer"
ORDER = [("gpui", False), ("gpui", True), ("rune", False), ("rune", True)]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def color(window):
    for label, expected in [("waiting", [0, 0, 255]), ("done", [255, 255, 0])]:
        if len(window["rgb"]) == 3 and max(abs(x - y) for x, y in zip(window["rgb"], expected)) <= 30:
            return label
    raise ValueError("unrecognized peer color")


def validate(row):
    opening, raised, before, after, final = row["windows"]
    release, ack = row["gate"]
    blocked = row["blocked"]
    require(opening["main"] != opening["peer"], "one window")
    focus = row["focus"]
    require(1 <= len(focus) <= 3 and focus[-1]["front"], "missing focus")
    checkpoints = [opening, raised, *focus, before, after, final]
    require(all(a["us"] < b["us"] for a, b in zip(checkpoints, checkpoints[1:])),
            "out of order")
    for sample in checkpoints:
        require(sample["pid"] == row["pid"] and sample["widths"][1] == 320
                and sample["widths"][0] > 800 and all(
                    sample[k] == opening[k] for k in ("main", "peer")), "window change")
    require(before["front"] and after["front"], "lost foreground")
    require(color(opening) == "waiting" and all(
        color(w) == ("waiting" if blocked else "done") for w in (raised, *focus, before, after)
    ), "wrong state")
    require(row["waiting"] < opening["us"] < raised["us"] < before["us"]
            and after["us"] < final["us"], "invalid window sequence")
    start, end = (after, final) if blocked else (opening, raised)
    require(start["us"] < release < ack < end["us"], "wrong release interval")
    require(row["x"] == 640 and row["y"] == (116 if row["host"] == "gpui" else 84), "marker")
    previous = before["us"]
    require(len(row["traces"]) == 6, "incomplete launch")
    for i, trace in enumerate(row["traces"]):
        require(previous < trace["post"], "overlap")
        timing = crossing(trace, i % 2 == 0, picked=True)
        previous = trace["frames"][-1][0]
        require(previous < after["us"] and len(trace["requests"]) == 3, "incomplete trace")
        cursor = trace["post"]
        for begin, sent, done, stale in trace["requests"]:
            require(cursor <= begin < sent < done < previous and type(stale) is bool, "request")
            cursor = done
        yield timing


def report():
    hashes = {name: digest for digest, name in (line.split() for line in
              (ROOT / "raw/desktop/builds.sha256").read_text().splitlines())}
    data = {}
    last = 0
    for block, name in [(1, "second"), (0, "first")]:
        lines = (RAW / f"{name}.jsonl").read_text().splitlines()
        require(len(lines) == len(ORDER), "incomplete block")
        for line, arm in zip(lines, ORDER if block == 0 else reversed(ORDER)):
            row = json.loads(line)
            require((row["host"], row["blocked"]) == arm and row["block"] == block
                    and row["sha256"] == hashes[arm[0]] and row["visible"] > last, "order/build")
            timings = list(validate(row))
            last = row["windows"][-1]["us"]
            stale = sum(q[3] for trace in row["traces"] for q in trace["requests"])
            print(block, *arm, "final", color(row["windows"][-1]), "stale", stale,
                  "gate_us", row["gate"][0] - row["waiting"])
            data.setdefault(arm, []).extend(timings[1:])
    for arm in ORDER:
        for key in ("first", "near"):
            values = [t[key] for t in data[arm]]
            print(*arm, key, "warm_us", len(values), median(values), max(values))
            if arm[1]:
                change = [v - t[key] for v, t in zip(values, data[arm[0], False])]
                print("blocked minus done (us)", min(change), median(change), max(change))


if __name__ == "__main__":
    report()
