"""Break down time to worker completion by position in a burst."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
POSITIONS = runpy.run_path(str(HERE / "benchmark_series.py"))["burst_positions"]
COLORS = ("#b35a33", POST)


def chart():
    rows = POSITIONS(HERE / "drain-stream/events.csv")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="848" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">The wait for a free worker grows during a burst</title>'
          '<desc id="desc">Medians in milliseconds by click position for the original and '
          'early dispatch builds. Each chart has a separate vertical scale.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 848, "#f9faf8")
    text(40, 38, "MOONFRAME / RUNE / macOS GUEST", 14, POST, 700)
    text(38, 85, "Where the head start went", 37, INK, 700)
    text(40, 123, "Median time in milliseconds by click position. Two bursts in each of six windows per build.", 18)
    for i, name in enumerate(("Baseline", "Early press")):
        rect(40+i*145, 151, 17, 14, COLORS[i])
        text(66+i*145, 164, name, 17, INK, 500)
    text(1060, 164, "Each panel has its own scale", 16, MUTED, 400, "end")
    for index, (key, label) in enumerate((("send", "Mouse-up to dispatch"), ("wait", "Dispatch to worker start"),
                                          ("compute", "Worker computation"), ("finish", "Mouse-up to completion"))):
        left = 89 + 530*(index%2)
        bottom = 410 + 273*(index//2)
        text(left-48, bottom-186, label, 21, INK, 600)
        values = [[median(pair[i][key] for pair in pairs)/1000 for pairs in rows.values()] for i in (0, 1)]
        ceiling = 20 * max(1, ceil(max(map(max, values))/20))
        for step in range(3):
            y = bottom-77*step
            rect(left, y, 378, 1, "#d5e0e1")
            text(left-13, y+5, ceiling*step//2, 15, MUTED, 400, "end")
        for j, pos in enumerate(rows):
            text(left+j*54, bottom+26, pos, 15, MUTED, 400, "middle")
        for arm, series in enumerate(values):
            pts = [(left+j*54, bottom-154*v/ceiling) for j, v in enumerate(series)]
            coords = " ".join(f"{x},{y:.2f}" for x, y in pts)
            color = COLORS[arm]
            print(f'<polyline points="{coords}" fill="none" stroke="{color}" stroke-width="2.8"/>')
            for x, y in pts:
                print(f'<circle cx="{x}" cy="{y:.2f}" r="4.8" fill="{color}" stroke="white"/>')
            shift = 9 if abs(values[0][-1]-values[1][-1])*154/ceiling < 19 else 0
            offset = shift if series[-1] <= values[1-arm][-1] else -shift
            text(x+12, y+offset+5, f"{series[-1]:.1f}", 16, color, 600)
    text(550, 754, "Click position in each burst", 17, INK, 500, "middle")
    rect(40, 775, 1020, 1, "#d5e0e1")
    text(40, 813, "Completion is measured directly. Medians do not add. Worker time also varied between builds.", 17, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
