"""Draw each paired redraw difference and its build order, in microseconds."""
from math import ceil
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from controlled import binding_pairs


def chart():
    groups = binding_pairs()
    modes = [("ordinary", "Ordinary redraw"), ("pointer", "Mouse held"), ("space", "Space held")]
    limit = 25 * ceil(max(abs(row[-1]) for mode, _ in modes
                          for row in groups[mode, "draw"].values()) / 25)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1050" height="659" '
          'role="img" aria-labelledby="title desc"><title id="title">GPUI redraw costs</title>'
          '<desc id="desc">Each point is the change in median draw time between two processes. '
          'Rows split the observations by run order.</desc><g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1050, 659, "#f9faf8")
    text(40, 40, "MOONFRAME / GPUI / 512 VISIBLE CELLS", 14, POST, 700)
    text(38, 87, "What does canceling a stale press cost?", 36, INK, 700)
    text(40, 125, "Each dot shows the change in one process pair’s median redraw time. Left is faster with the patch.", 18)
    left, scale = 603, 287
    for tick in (-1, -0.5, 0, 0.5, 1):
        x = left + tick * scale
        rect(x, 189, 1, 345, "#d7dfe4" if tick else "#768994")
        text(x, 177, f"{tick*limit:+g}" if tick else "0 µs", 15, MUTED, 400, "middle")
    text(1006, 177, "Median", 15, MUTED, 600, "end")
    for j, (mode, name) in enumerate(modes):
        runs = groups[mode, "draw"]
        y = 244 + j*116
        if j:
            rect(40, y-58, 970, 1, "#d7dfe4")
        text(40, y-8, name, 19, INK, 700)
        stock = median(r[1] for r in runs.values()) / 1000
        patch = median(r[2] for r in runs.values()) / 1000
        text(40, y+21, f"{stock:.3f} → {patch:.3f} ms", 16, MUTED)
        for k, (order, color) in enumerate((("AB", POST), ("BA", "#a34b24"))):
            changes = [v for o, _, _, v in runs.values() if o == order]
            for n, value in enumerate(changes):
                x = left + scale * value / limit
                cy = y - 21 + k*42 + (n % 3 - 1) * 9
                print(f'<circle cx="{x:.2f}" cy="{cy}" r="4.7" fill="{color}" opacity=".78"/>')
            x = left + scale * median(changes) / limit
            rect(x-1.5, y-39+k*42, 3, 36, color)
        change = median(r[3] for r in runs.values())
        text(1006, y+5, f"{change:+.1f} µs", 18, INK, 700, "end")
    rect(40, 536, 970, 1, "#d7dfe4")
    for label, color, x in (("Stock first", POST, 40), ("Patch first", "#a34b24", 205)):
        rect(x, 565, 14, 14, color)
        text(x+23, 578, label, 16, INK, 600)
    text(1006, 578, "Bars mark order medians. Right column pairs all 24 runs.", 16, MUTED, 400, "end")
    text(40, 622, "Test window, 60 warm draws per process per mode. Timing excludes input dispatch and display.", 16, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
