"""Check how the Luau work immediately before reading varied across launches."""
from math import ceil
from pathlib import Path
import runpy
from statistics import correlation

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
SERIES = runpy.run_path(str(HERE / "benchmark_series.py"))
RULE = "#d5e0e1"
COLORS = {"baseline": "#b35a33", "candidate": POST}


def dot(x, y, arm):
    print(f'<circle cx="{x:.2f}" cy="{y:.2f}" r="6" fill="{COLORS[arm]}" stroke="white" stroke-width="1.5"/>')


def chart():
    launches = SERIES["reader_launches"](HERE / "raw/reader-hosts/samples.csv")
    points = [(host, arm, t["view"]/1000, t["read"]/1000)
              for (host, _, arm, phase), t in launches.items() if phase == "warm"]
    xmax = ceil(max(x for _, _, x, _ in points))
    ymax = ceil(max(y for _, _, _, y in points))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1090" height="630" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">The Luau view and checked reader varied together</title>'
          '<desc id="desc">One dot per live launch. Horizontal position shows time spent '
          'in the view before traversal. Vertical position shows time spent reading the tree.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1090, 630, "#f9faf8")
    text(40, 38, "MOONFRAME / LUAU / MACOS GUEST", 14, POST, 700)
    text(38, 86, "Slow reads often followed slow views", 37, INK, 700)
    text(40, 123, "Each dot is one launch. Both axes use medians of the same warm selection changes.", 17)
    for i, (arm, label) in enumerate((("baseline", "Iterator"), ("candidate", "Callback"))):
        dot(833+120*i, 117, arm)
        text(846+120*i, 123, label, 16)
    for i, host in enumerate(("gpui", "rune")):
        x0 = 92 + i*528
        subset = [(arm, x, y) for h, arm, x, y in points if h == host]
        _, views, reads = zip(*subset, strict=True)
        text(x0, 185, ("GPUI", "Rune")[i], 23, INK, 700)
        text(x0+410, 185, f"r = {correlation(views, reads):.3f}", 18, MUTED, 600, "end")
        for j in range(ymax+1):
            y = 485 - 266*j/ymax
            text(x0-14, y+5, f"{j} ms", 15, MUTED, 400, "end")
            rect(x0, y, 410, 1, RULE)
        for j in range(xmax+1):
            x = x0+410*j/xmax
            text(x, 513, f"{j} ms", 15, MUTED, 400, "middle")
            rect(x, 219, 1, 266, RULE)
        for arm, x, y in subset:
            dot(x0+410*x/xmax, 485-266*y/ymax, arm)
        text(x0+205, 550, "Luau view time →", 17, INK, 500, "middle")
    text(40, 599, "Vertical axis shows checked read time. Pearson’s r describes how the two clocks moved together across builds.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
