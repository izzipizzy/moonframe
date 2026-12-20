"""Contrast guard costs and window capture times in the ABBA review experiment."""
from csv import DictReader
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/capture-budget"
OVER = "#b44415"
RULE = "#d3dede"


def data(name):
    with (RAW / name).open() as source:
        return list(DictReader(source))


def chart():
    core, samples = data("core.csv"), data("samples.csv")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="714" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">The cost of checking a live snapshot</title>'
          '<desc id="desc">The faster check reduced window capture to around nine milliseconds. '
          'Four of six previews on each renderer still exceeded the 8.33 millisecond target.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1120, 714, "#f9faf8")
    text(40, 38, "MOONFRAME   /   LIVE REVIEW   /   DEBUG BUILDS", 14, POST, 700)
    text(38, 84, "The cost of checking a live snapshot", 38, INK, 700)
    text(40, 124, "One tree   ·   median of 12 passes per fixture", 18, INK, 600)
    cols = (570, 818, 1074)
    for x, title in zip(cols, ("Format and count", "Count fixed fields directly", "First copy")):
        text(x, 164, title, 16, MUTED, 600, "end")
    for i, (layout, n) in enumerate(dict.fromkeys((r["layout"], r["rows"]) for r in core)):
        rows = [r for r in core if (r["layout"], r["rows"]) == (layout, n)]
        line = 200 + i * 40
        rect(40, line-25, 1034, 1, RULE)
        text(40, line, f"{layout.title()}   /   {int(n):,} rows", 18, INK, 500)
        for col, metric in zip(cols, ("debug_us", "guard_us", "clone_us")):
            ms = median(float(r[metric]) for r in rows)/1000
            text(col, line, f"{ms:.3f} ms", 18, POST if metric == "guard_us" else INK, 600, "end")
    text(40, 345, "Four dense lists of 96 rows   ·   capture time for each preview", 20, INK, 600)
    text(1074, 345, "Median", 16, MUTED, 600, "end")
    for tick in (0, 5, 8.33, 15, 20, 25, 30):
        x = 273 + tick*22
        color = OVER if tick == 8.33 else MUTED
        rect(x, 396, 1, 212, OVER if tick == 8.33 else RULE)
        text(x, 384, f"{tick} ms", 14, color, anchor="middle")
    for i, (host, arm) in enumerate((("gpui", "baseline"), ("gpui", "optimized"),
                                      ("rune", "baseline"), ("rune", "optimized"))):
        values = [float(r["capture_us"])/1000 for r in samples
                  if r["renderer"] == host and r["arm"] == arm]
        line = 422 + i*55
        color = POST if arm == "optimized" else MUTED
        text(40, line+6, "GPUI" if host == "gpui" else "Rune", 18, INK, 600)
        text(123, line+6, "New check" if arm == "optimized" else "Original", 17, color)
        rect(273, line, 660, 1, RULE)
        for j, value in enumerate(values):
            print(f'<circle cx="{273+22*value:.2f}" cy="{line-15+j*6}" r="5" fill="{color}" stroke="white"/>')
        text(1074, line+6, f"{median(values):.2f} ms", 19, color, 600, "end")
    text(40, 649, "Each build ran twice per renderer. Each process made three previews for stale rejection, apply and undo.", 17)
    text(40, 681, "The orange line marks 8.33 ms. Capture excludes worker replay, the completion callback and display.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
