"""Show all process-level contrasts at four different timing boundaries."""
from math import ceil
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))
from controlled import alternating_windows

ROWS = (("read", "Checked traversal"), ("view", "Luau view"),
        ("combined", "View + traversal"), ("post_to_marker", "Click to color marker"))


def chart():
    rows = alternating_windows(HERE / "raw/reader-alternate/samples.csv")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="848" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">One traversal per live view</title>'
          '<desc id="desc">Each dot compares the new and previous readers in one launch. '
          'Negative changes mean the newer reader was faster in that launch.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 848, "#f9faf8")
    text(40, 38, "MOONFRAME / LUAU / macOS GUEST", 14, POST, 700)
    text(38, 86, "One reader per draw, both in one window", 37, INK, 700)
    text(40, 123, "Each dot is one launch. Match draws with the same selection, then take the median change in time.", 17)
    text(40, 154, "New minus previous, in milliseconds. Negative means earlier. Each pair of rows has its own scale.", 16, MUTED)
    text(1060, 193, "Median", 15, MUTED, 600, "end")
    for i, (key, label) in enumerate(ROWS):
        top = 214 + 142*i
        peak = max(abs(r[3])/1000 for host in ("gpui", "rune") for r in rows[host, key])
        step = .1 if peak < 1 else 1
        scale = max(step, ceil(peak/step)*step)
        text(40, top+53, label, 18, INK, 600)
        for n in (-1, 0, 1):
            x = 613 + 280*n
            rect(x, top, 1, 97, MUTED if n == 0 else "#d5e0e1")
            text(x, top-10, f"{scale*n:+g}" if n else "0", 15, MUTED, 400, "middle")
        for j, host in enumerate(("gpui", "rune")):
            y = top+24+49*j
            text(296, y+5, "GPUI" if not j else "Rune", 16, MUTED, 600, "end")
            rect(333, y, 560, 1, "#d5e0e1")
            changes = [row[3]/1000 for row in rows[host, key]]
            # Offset nearby dots vertically without changing the measured time.
            placed = []
            for change in sorted(changes):
                x = 613 + 280*change/scale
                color = POST if change < 0 else "#b35a33"
                dy = next(offset for offset in (0, -12, 12, -21, 21)
                          if all((x-px)**2 + (offset-py)**2 >= 11**2 for px, py in placed))
                placed.append((x, dy))
                print(f'<circle cx="{x:.2f}" cy="{y+dy:.2f}" r="5.4" fill="{color}" stroke="white"/>')
            text(1060, y+6, f"{median(changes):+.3f}", 19, INK, 600, "end")
    rect(40, 766, 1020, 1, "#d5e0e1")
    text(40, 806, "The marker uses the guest capture timestamp. It includes event delivery, rendering and display scheduling.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
