"""Draw all 64 guest trials from validated block records. Stdout is an SVG."""
from html import escape
from math import ceil
from pathlib import Path
import runpy
from statistics import median

REPORT = Path(__file__).resolve().parents[1] / "startup-dispatch/report.py"
BUILDS = (
    ("gpui-parallel", "GPUI", "Parallel · deferred"),
    ("rune-parallel", "Rune", "Parallel · deferred"),
    ("defer", "Rune", "Serial · deferred"),
    ("rune", "Rune", "Serial · eager"),
)
INK, MUTED = "#132d42", "#486176"
POST, DRAW = "#096c74", "#f49951"


def text(x, y, value, size=15, fill=INK, weight=400, anchor="start"):
    print(f'<text x="{x}" y="{y}" font-size="{size}" fill="{fill}" font-weight="{weight}" '
          f'text-anchor="{anchor}">{escape(str(value))}</text>')


def rect(x, y, width, height, fill):
    print(f'<rect x="{x:.2f}" y="{y}" width="{width:.2f}" height="{height}" fill="{fill}"/>')


def chart():
    data = dict(runpy.run_path(str(REPORT))["groups"]())
    longest = max(row["first"] for name, rows in data.items() if "-minus-" not in name
                  for row in rows.values())
    step = max(25, ceil(longest / 100000) * 25)
    scale = 336 / (4 * step * 1000)
    print('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1160 842" '
          'width="1160" height="842" role="img" aria-labelledby="title description">')
    print('<title id="title">The first click after launch</title>'
          '<desc id="description">Milliseconds from a posted click to the first visible change. '
          'Each bar represents one process, split at shell dispatch. Eight blocks per build '
          'and input delay, with median totals at the right.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 842, "#f9faf8")
    text(38, 42, "MOONFRAME   /   macOS GUEST", 14, POST, 700)
    text(1119, 42, "16 DEC 2026", 14, POST, 700, "end")
    text(36, 88, "The first click after launch", 38, INK, 700)
    text(38, 120, "Time from posting the click to the first visible change, in milliseconds", 19, MUTED)
    for x, color, label in ((38, POST, "Click to shell dispatch"), (268, DRAW, "Dispatch to visible change")):
        rect(x, 145, 17, 12, color)
        text(x+25, 157, label, 16)
    text(1119, 157, "8 processes per group  /  64 launches", 16, MUTED, anchor="end")
    for col, (suffix, heading) in enumerate((("now", "No added wait"), ("later", "1 s requested wait"))):
        x = 225 + col * 469
        text(x, 203, heading, 20, INK, 700)
        text(x+422, 231, "Median", 14, MUTED, 600, "end")
        for tick in range(5):
            pos = x + tick * 84
            text(pos, 231, step * tick, 14, MUTED, anchor="middle")
            rect(pos, 241, 1, 510, "#d5dfdf")
        for group, (base, label, detail) in enumerate(BUILDS):
            y = 254 + group * 129
            if col == 0:
                text(38, y+39, label, 22, INK, 700)
                text(38, y+64, detail, 16, MUTED)
            rows = data[f"{base}-{suffix}"]
            for block, row in sorted(rows.items()):
                top = y + 12 * block
                dispatch = row["dispatch"] * scale
                rect(x, top, dispatch, 9, POST)
                rect(x+dispatch, top, row["dispatch_to_first"] * scale, 9, DRAW)
            middle = median(row["first"] for row in rows.values()) / 1000
            text(x+422, y+54, f"{middle:.1f}", 19, INK, 700, "end")
    rect(38, 765, 1081, 1, "#cad8d8")
    text(38, 792, "Bars follow the same eight blocks from top to bottom. The clock starts after the wait. Actual wait times varied.", 16, MUTED)
    text(38, 818, "Source  /  startup-dispatch · 248 components · warm file caches possible · variable host load", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
