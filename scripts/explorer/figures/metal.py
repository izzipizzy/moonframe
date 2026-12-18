"""Show the CPU intervals ending at the linked commit and the sample afterward."""
from collections import defaultdict
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from reader_timing import HERE, matched_clicks

ROWS = (
    ("read", "Checked Luau read"),
    ("read_commit", "Read end to commit"),
    ("view_commit", "View start to commit"),
    ("post_commit", "Click to commit"),
    ("commit_callback", "Commit to observer"),
    ("total", "Click to display label"),
)


def chart():
    cells = defaultdict(lambda: defaultdict(list))
    source = HERE / "raw/reader-submit/samples.csv"
    for (host, launch, *_), (a, b) in matched_clicks(source, "reader-submit"):
        for metric, _ in ROWS:
            x, y = a[metric], b[metric]
            cells[host, metric][launch].append((x, y, y-x))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="846" '
          'role="img" aria-labelledby="title desc"><title id="title">Luau to Metal</title>'
          '<desc id="desc">On each host, matched clicks compare the current checked reader '
          'to the previous reader. Each colored square represents one launch.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1080, 846, "#f9faf8")
    text(42, 40, "MOONFRAME / LUAU / METAL", 14, POST, 700)
    text(40, 86, "How far does the reader saving travel?", 36, INK, 700)
    text(42, 125, "Each click links to a Metal commit by a tag in the captured image. Times are medians in milliseconds.", 17)
    for j, host in enumerate(("gpui", "rune")):
        y = 182 + j*295
        text(42, y, ("GPUI", "Rune")[j], 23, INK, 700)
        for x, title in zip((469, 601, 785, 1032), ("Previous", "Current", "Paired change", "Launch order"), strict=True):
            text(x, y, title, 16, MUTED, 600, "end")
        for i, (metric, title) in enumerate(ROWS):
            yy = y + 42 + i*40
            weight = 700 if metric in ("read", "view_commit", "post_commit") else 400
            rect(42, yy-26, 990, 1, "#d7e0e1")
            text(42, yy, title, 17, INK, weight)
            triples = [tuple(median(col)/1000 for col in zip(*pairs, strict=True))
                       for _, pairs in sorted(cells[host, metric].items())]
            for k, x in enumerate((469, 601, 785)):
                value = median(row[k] for row in triples)
                text(x, yy, f"{value:+.3f}" if k == 2 else f"{value:.3f}", 17, INK, weight, "end")
            for n, (_, _, delta) in enumerate(triples):
                rect(845+24*n, yy-14, 19, 15, POST if delta < 0 else "#b35a33" if delta > 0 else "#bcc9cf")
    rect(42, 749, 990, 1, "#d7e0e1")
    for x, color, label in ((42, POST, "Shorter"), (171, "#b35a33", "Longer")):
        rect(x, 772, 16, 14, color)
        text(x+23, 785, label, 16)
    text(1032, 785, "12 pairs per launch. Pair first, then take medians. Intervals overlap.", 16, MUTED, 400, "end")
    text(42, 820, "The observer checks the new color. Display labels come from the stream. Physical presentation is unknown.", 16, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
