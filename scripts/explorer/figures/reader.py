"""Compare serial release reads and separate whole previews without the inner clocks."""
from collections import defaultdict
from csv import DictReader
from math import ceil
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/reader-replay"
ARMS = ("baseline", "candidate")
COLORS = (MUTED, POST)
RULE = "#d5e0e1"


def previews(name):
    with (RAW / name).open() as source:
        rows = list(DictReader(source))
    stages = defaultdict(set)
    for row in rows:
        if row["case"] != "dense-96-4" or row["arm"] not in ARMS:
            raise ValueError("unexpected reader fixture")
        stages[row["arm"], row["run"]].add(row["phase"])
    if not rows or len(rows) != 3 * len(stages) or any(
        group != {"stale", "apply", "undo"} for group in stages.values()
    ):
        raise ValueError("incomplete reader run")
    return [[row for row in rows if row["arm"] == arm] for arm in ARMS]


def chart():
    profile = previews("samples.csv")
    clean = previews("clean.csv")
    with (RAW / "pairs.csv").open() as f:
        gains = [float(row["reduction_pct"]) for row in DictReader(f)]
    wins = sum(g > 0 for g in gains)
    elapsed = [[float(r["reply_us"]) / 1000 for r in rows] for rows in clean]
    step = 5 * ceil(max(map(max, elapsed)) / 25)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1090" height="894" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">How much time goes into reading a Luau view?</title>'
          '<desc id="desc">Median table scan and checked read timings from instrumented '
          'builds. The lower chart uses separate runs without the inner timers.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1090, 894, "#f9faf8")
    text(40, 38, "MOONFRAME   /   LUAU   /   SERIAL RELEASE WORKER", 14, POST, 700)
    text(38, 85, "How much time goes into reading a Luau view?", 37, INK, 700)
    text(40, 122, "Four consumers, 96 rows each. Every preview checks both the original and proposed views.", 18)
    text(40, 179, "Inside the reader", 22, INK, 700)
    text(1050, 179, f"Median of {len(profile[0])} instrumented previews per build", 16, MUTED, anchor="end")
    for x, label in ((40, "Table traversal"), (493, "Tables"), (761, "Field scans"), (1050, "Full checked read")):
        text(x, 218, label, 16, MUTED, 600, "start" if x == 40 else "end")
    for i, rows in enumerate(profile):
        y = 256 + i*44
        rect(40, y-25, 1010, 1, RULE)
        text(40, y, ("Per-entry iterator", "Single traversal callback")[i], 18, COLORS[i], 600)
        text(493, y, f"{median(int(r['tables']) for r in rows):,.0f}", 18, INK, 500, "end")
        for x, key in ((761, "fields_us"), (1050, "read_us")):
            ms = median(float(r[key]) for r in rows)/1000
            text(x, y, f"{ms:.2f} ms", 18, COLORS[i], 600, "end")
    text(40, 338, "Scan and read timings overlap. Each sums work across eight draws per preview.", 16, MUTED)
    text(40, 396, "Command to ready reply", 22, INK, 700)
    text(1050, 396, "Separate builds without the inner timers", 16, MUTED, anchor="end")
    for tick in range(6):
        x = 252 + tick*130
        rect(x, 449, 1, 122, RULE)
        text(x, 437, f"{tick*step} ms", 15, MUTED, anchor="middle")
    text(1050, 437, "Median", 15, MUTED, 600, "end")
    for i, values in enumerate(elapsed):
        y = 479 + i*62
        text(40, y+6, ("Iterator", "Callback")[i], 18, COLORS[i], 600)
        rect(252, y, 650, 1, RULE)
        for j, value in enumerate(values):
            x = 252 + 130*value/step
            dy = 37*((j+.5)/len(values)-.5)
            print(f'<circle cx="{x:.2f}" cy="{y+dy:.2f}" r="4.5" fill="{COLORS[i]}" stroke="white"/>')
        text(1050, y+6, f"{median(values):.2f} ms", 19, COLORS[i], 600, "end")
    text(40, 613, f"One dot per preview. Each build ran in {len(clean[0])//3} processes with a stale decision, an approval and an undo in each.", 17)
    text(40, 645, "Timing ends at the preview reply, before the decision, file write, reload or display.", 16, MUTED)
    rect(40, 674, 1010, 1, RULE)
    text(40, 718, "Repeat with the same binaries", 22, INK, 700)
    text(1050, 718, f"Replay faster in {wins} of {len(gains)} pairs", 17, POST, 600, "end")
    width = 944 / len(gains)
    limit = 5 * ceil(max(3, max(map(abs, gains))) / 5)
    scale = 38 / limit
    for sign in (1, 0, -1):
        y = 779 - sign*38
        text(94, y+5, f"{sign*limit:+}%" if sign else "0%", 15, MUTED, anchor="end")
        rect(106, y, 944, 1, MUTED if not sign else RULE)
    for i, gain in enumerate(gains):
        rect(106+i*width+2, 779-max(0, gain*scale), width-4, abs(gain*scale), POST if gain > 0 else "#b35a33")
    text(40, 844, f"Replay time saved per pair, in run order. Bars above the line are faster. Median saving {median(gains):+.2f}%.", 16)
    text(40, 871, "Each pair compares two process medians. Replay excludes capture, completion and transport.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
