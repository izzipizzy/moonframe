"""Draw each capture in the alternating dense-list repeat. SVG to stdout."""
import csv
from itertools import groupby
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/review-scale/repeat/samples.csv"
PREPARE = "#bd531e"


def chart():
    with RAW.open() as f:
        data = list(csv.DictReader(f))
    print('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1160 878" '
          'width="1160" height="878" role="img" aria-labelledby="title desc">')
    print('<title id="title">What remains after removing a tree copy?</title>'
          '<desc id="desc">Each bar shows collection and preparation for one review of '
          'four lists of 96 rows. All 24 calls exceeded the 8.33 millisecond reference.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 878, "#f9faf8")
    text(36, 39, "MOONFRAME   /   FOUR DENSE LISTS   /   DEBUG TEST WINDOWS", 14, POST, 700)
    text(1124, 39, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 86, "What remains after removing a tree copy?", 38, INK, 700)
    text(36, 124, "Each bar is one capture of 384 rows. We ran the original build first and last on each renderer.", 19)
    for x, color, label in ((36, POST, "Collect snapshots"), (245, PREPARE, "Prepare worker job")):
        rect(x, 150, 16, 16, color)
        text(x+24, 164, label, 16, color, 600)
    text(1124, 164, "Dashed line  /  one 120 Hz frame", 16, MUTED, 500, "end")
    text(36, 206, "Run order", 15, MUTED)
    text(211, 206, "Decision", 15, MUTED)
    text(1124, 206, "Total", 15, MUTED, anchor="end")
    for tick in (0, 8.33, 20, 30, 40, 50):
        x = 316 + tick*14
        text(x, 206, f"{tick:g} ms", 14, MUTED, anchor="middle")
        rect(x, 217, 1, 576, "#d2dfdf")
    y = 217
    for (host, arm, run), rows in groupby(data, lambda r: (r["renderer"], r["arm"], r["run"])):
        text(36, y+29, ("GPUI" if host == "gpui" else "Rune") + "   " + run, 18, INK, 600)
        text(36, y+51, "Original" if arm == "baseline" else "Shared tree", 16, MUTED)
        for row in rows:
            total = float(row["capture_us"])/1000
            collect = float(row["collect_us"])/1000
            text(211, y+17, row["phase"].title(), 14, MUTED)
            rect(316, y+6, collect*14, 12, POST)
            rect(316+collect*14, y+6, (total-collect)*14, 12, PREPARE)
            text(1124, y+17, f"{total:.2f} ms", 15, INK, 500, "end")
            y += 24
        rect(36, y, 1088, 1, "#cbdadb")
    print('<path d="M432.62 217 v576" stroke="#142937" stroke-width="2" stroke-dasharray="4 3"/>')
    text(36, 825, "The owner and state checks are included. Each call ends before replay, approval, writing or drawing.", 16)
    text(36, 852, "Source  /  review-scale/repeat  ·  Two launches per build and renderer. Each launch has three related previews.", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
