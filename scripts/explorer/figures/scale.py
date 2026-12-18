"""Show the two separate window callbacks. stdout is an SVG."""
import csv
from collections import defaultdict
from math import log10
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/review-scale/samples.csv"
RUNE = "#9d491b"
LIMIT = 8.33


def cases():
    data = defaultdict(list)
    with RAW.open() as file:
        for row in csv.DictReader(file):
            case = row["layout"], int(row["rows"]), int(row["consumers"])
            data[case, row["renderer"], row["arm"]].append(row)
    return data


def draw():
    groups = cases()
    arms = sorted({key[2] for key in groups})
    order = list(dict.fromkeys(case for case, _, _ in groups))
    metrics = ("capture_us", "complete_us")
    def position(ms):
        if not 0.1 <= ms <= 200:
            raise ValueError("timing outside axis")
        return 284 * log10(ms * 10) / log10(2000)

    height = 310 + len(order) * 96
    print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="{height}" '
          f'viewBox="0 0 1160 {height}" role="img" aria-labelledby="title desc">')
    print('<title id="title">Review work on the window thread</title>'
          '<desc id="desc">Median and maximum time for the capture callback and the '
          'completion callback. Rows show declared and materialized sizes.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, height, "#f9faf8")
    text(36, 39, "MOONFRAME   /   REVIEW   /   DEBUG TEST WINDOWS", 14, POST, 700)
    text(1124, 39, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 85, "How long is the window busy during a preview?", 36, INK, 700)
    text(36, 122, "Dots show medians. Ticks mark the slowest call. The dashed line marks 8.33 ms. Both axes use a log scale.", 18)
    text(36, 166, "List per consumer", 16, INK, 600)
    text(228, 166, "Host", 16, INK, 600)
    for x, label in ((350, "Capture and prepare"), (756, "Check and complete")):
        text(x, 166, label, 17, INK, 600)
        text(x+366, 166, "Median ms", 14, MUTED, 600, "end")
        for value in (0.1, 1, 10, 100):
            text(x+position(value), 193, f"{value:g} ms", 13, MUTED, anchor="middle")
            rect(x+position(value), 203, 1, 96*len(order), "#ccdada")
        boundary = x + position(LIMIT)
        print(f'<path d="M {boundary} 203 v {96*len(order)}" stroke="#815173" stroke-dasharray="4 3"/>')
    y = 204
    for case in order:
        layout, size, count = case
        rows = [int(s["visible_rows"]) for (c, _, _), samples in groups.items() if c == case for s in samples]
        shown = str(min(rows)) if min(rows) == max(rows) else f"{min(rows)}–{max(rows)}"
        rect(36, y, 1088, 1, "#cddcdc")
        text(36, y+29, f"{layout.title()}   {size:,} × {count}", 18, INK, 600)
        text(36, y+54, f"{shown} built in total", 15, MUTED)
        for i, (host, color) in enumerate((("gpui", POST), ("rune", RUNE))):
            for j, arm in enumerate(arms):
                line = y + 17 + i*43 + j*18
                samples = groups[case, host, arm]
                if len(samples) != 6:
                    raise ValueError("expected two journeys with three previews each")
                text(228, line+5, ("GPUI" if not i else "Rune") + "  " + arm, 13, color)
                for x, metric in zip((350, 756), metrics):
                    times = [float(s[metric])/1000 for s in samples]
                    tip = median(times)
                    dot, slow = x + position(tip), x + position(max(times))
                    rect(dot, line-0.75, slow-dot, 1.5, color)
                    print(f'<circle cx="{dot}" cy="{line}" r="4" fill="{color}"/>')
                    rect(slow-1, line-5, 2, 10, color)
                    text(x+366, line+5, f"{tip:.3f}", 15, INK, 500, "end")
        y += 96
    rect(36, y, 1088, 1, "#cddcdc")
    text(36, y+36, "Six previews per dot, including stale, apply and undo. Built rows include virtual overscan across all consumers.", 16)
    text(36, y+68, "Source  /  review-scale  ·  Load varied across builds. Worker replay, rendering and display are outside these timings.", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    draw()
