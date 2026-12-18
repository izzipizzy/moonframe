"""Show reader costs from independent, balanced launches on both live hosts."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
SERIES = runpy.run_path(str(HERE / "benchmark_series.py"))
RULE = "#d5e0e1"
SLOWER = "#b35a33"


def chart():
    launches = SERIES["reader_launches"](HERE / "raw/reader-hosts/samples.csv")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1090" height="680" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Reading the same Luau view in two live windows</title>'
          '<desc id="desc">Each bar is one matched pair of process medians. A bar above '
          'zero means the callback traversal read the checked view faster.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1090, 680, "#f9faf8")
    text(40, 38, "MOONFRAME / LUAU / MACOS GUEST", 14, POST, 700)
    text(38, 86, "Did the reader get faster in live windows?", 37, INK, 700)
    text(40, 122, "Same 96 conversations, same selection changes. Each bar compares two launches of the same renderer.", 17)
    panels = []
    for host in ("gpui", "rune"):
        rounds = sorted({r for h, r, _, _ in launches if h == host}, key=int)
        series = [[launches[host, r, arm, "warm"]["read"] for r in rounds]
                  for arm in ("baseline", "candidate")]
        gains = [100*(1-b/a) for a, b in zip(*series, strict=True)]
        panels.append((series, gains))
    limit = max(5, 5*ceil(max(abs(v) for _, gains in panels for v in gains)/5))
    for i, (series, gains) in enumerate(panels):
        x = 40 + i*530
        text(x, 186, ("GPUI", "Rune")[i], 24, INK, 700)
        text(x+480, 186, f"{sum(v>0 for v in gains)} of {len(gains)} faster", 18, POST, 600, "end")
        for sign in (1, 0, -1):
            y = 325-sign*88
            text(x+54, y+5, f"{sign*limit:+}%" if sign else "0%", 15, MUTED, 400, "end")
            rect(x+65, y, 415, 1, RULE if sign else MUTED)
        width = 415/len(gains)
        for j, value in enumerate(gains):
            height = value/limit*88
            left = x+65+j*width
            rect(left+6, 325-max(0, height), width-12, abs(height), POST if height>0 else SLOWER)
            text(left+width/2, 439, j+1, 15, MUTED, 400, "middle")
        for y, label, value in (
            (486, "Iterator", f"{median(series[0])/1000:.3f} ms"),
            (518, "Callback", f"{median(series[1])/1000:.3f} ms"),
            (550, "Median paired saving", f"{median(gains):+.2f}%"),
        ):
            text(x, y, label, 18, INK, 500)
            text(x+480, y, value, 19, INK, 600, "end")
    rect(40, 580, 1010, 1, RULE)
    text(40, 613, "Read time only. Each launch contributes one warm median. Bars above zero mean less time spent reading.", 17)
    text(40, 645, "Development hosts with optimized core. The clocks exclude layout, rendering and display.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
