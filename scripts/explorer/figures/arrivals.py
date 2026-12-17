"""Compare measured completion to a fixed-duration replay on the same sends."""
from math import ceil
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from serial_service import ARMS, BLOCKS, FIELDS, SERVICES, windows

FIXED = "#b35028"


def chart():
    groups = dict(windows())

    def curve(ms, arm, column):
        k = FIELDS.index(column)
        runs = [groups[ms, block, arm] for block in BLOCKS]
        return [median(row[k] for row in seq) / 1000 for seq in zip(*runs, strict=True)]

    print('<svg xmlns="http://www.w3.org/2000/svg" width="1060" height="822" '
          'role="img" aria-labelledby="title desc"><title id="title">Serial work in two bursts</title>'
          '<desc id="desc">The replay holds the send, handoff and publication costs fixed and '
          'removes work beyond the target on every job. The vertical scale changes by row.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1060, 822, "#f9faf8")
    text(42, 38, "MOONFRAME / RUNE / SERIAL PROVIDER", 14, POST, 700)
    text(40, 84, "How much delay carries to the next click?", 36, INK, 700)
    text(42, 121, "Time from posting each click to finishing its job, in ms. Each point is the median of six windows.", 18)
    text(42, 152, "Two bursts of eight clicks, scheduled 45 ms apart within each burst. The vertical scale changes by row.", 16, MUTED)
    for j, arm in enumerate(ARMS):
        x = 111 + j * 492
        text(x + 186, 201, ("Stock Rune", "Early single press")[j], 21, INK, 700, "middle")
        for i, ms in enumerate(SERVICES):
            top = 262 + 258 * i
            text(x, top-17, f"{ms} ms minimum service", 16, INK, 600)
            step = 10 if i == 0 else 50
            limit = 2 * step * ceil(max(max(curve(ms, a, "finish")) for a in ARMS) / (2 * step))
            for v in (0, limit // 2, limit):
                y = top + 154 - 154 * v / limit
                rect(x-6, y, 385, 1, "#ccdadd")
                text(x-18, y+5, v, 14, MUTED, 400, "end")
            for burst in (0, 1):
                left = x + burst * 210
                for label, color in (("finish", POST), ("fixed_finish", FIXED)):
                    data = curve(ms, arm, label)[burst*8:burst*8+8]
                    points = [(left + 23*n, top+154-154*v/limit) for n, v in enumerate(data)]
                    coords = " ".join(f"{x1:.2f},{y1:.2f}" for x1, y1 in points)
                    print(f'<polyline points="{coords}" fill="none" stroke="{color}" stroke-width="2.2"/>')
                    for x1, y1 in points:
                        print(f'<circle cx="{x1}" cy="{y1:.2f}" r="3.6" fill="{color}"/>')
                for n in range(8):
                    text(left + n*23, top+176, n+1+8*burst, 13, MUTED, 400, "middle")
    rect(42, 721, 976, 1, "#ccdadd")
    for label, color, x in (("Observed", POST, 42), ("Replay at exact service target", FIXED, 229)):
        rect(x, 745, 14, 14, color)
        text(x+22, 758, label, 16, INK, 600)
    text(1016, 758, "Horizontal axis shows click order", 16, MUTED, 400, "end")
    text(42, 794, "Replay preserves measured sends, handoffs and publication costs. It models one change to the worker.", 16, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
