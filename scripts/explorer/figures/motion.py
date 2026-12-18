"""Draw every motion trial from its retained callbacks. Output SVG to stdout."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "motion-route/report.py"
ORANGE = "#c75819"


def chart():
    source = runpy.run_path(str(REPORT))
    trials = dict(source["groups"]())
    names = ("gpui-default", "gpui-none", "rune-default", "rune-none")
    samples = [t for name in names for t in trials[name].values()]
    limit = ceil(max(t["exact_callback"] for t in samples) / 100000) * 100
    scale = 645 / (limit * 1000)
    height = 362 + len(samples) * 18
    print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="{height}" '
          f'viewBox="0 0 1160 {height}" role="img" aria-labelledby="title desc">')
    print('<title id="title">When does the color finish changing?</title>'
          '<desc id="desc">Each line spans the first changed buffer and the first sustained '
          'exact green buffer after one click. Each dot and ring uses callback time.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, height, "#f9faf8")
    text(36, 39, "MOONFRAME   /   LUAU   /   MACOS GUEST", 14, POST, 700)
    text(1124, 39, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 87, "When does the color finish changing?", 38, INK, 700)
    text(36, 123, "Each row follows one posted click. Each renderer uses one executable for both styles.", 19)
    key(42, 157, True)
    text(58, 162, "First change", 16)
    key(214, 157, False)
    text(230, 162, "Exact green holds", 16)
    text(1124, 162, "A ring around a dot means the same sample met both tests.", 16, MUTED, 500, "end")
    for i in range(limit // 100 + 1):
        x = 214 + 100000 * i * scale
        text(x, 209, f"{i*100} ms", 14, MUTED, anchor="middle")
        rect(x, 220, 1, height-308, "#d4dfdf")
    text(36, 209, "Style", 15, MUTED)
    text(189, 209, "Block", 14, MUTED, anchor="end")
    text(1124, 193, "MEDIAN AFTER CLICK", 13, MUTED, 600, "end")
    text(1002, 212, "First (ms)", 15, POST, 600, "end")
    text(1124, 212, "Exact (ms)", 15, ORANGE, 600, "end")
    y = 238
    for name in names:
        host, mode = name.split("-")
        rows = trials[name]
        text(36, y + 14, "GPUI" if host == "gpui" else "Rune", 21, INK, 700)
        text(36, y + 39, "Default" if mode == "default" else "No transition", 16, MUTED)
        for x, field, color in ((1002, "first_callback", POST), (1124, "exact_callback", ORANGE)):
            value = median(t[field] for t in rows.values()) / 1000
            text(x, y + 26, f"{value:.2f}", 21, color, 600, "end")
        for block, row in sorted(rows.items()):
            first = 214 + row["first_callback"] * scale
            exact = 214 + row["exact_callback"] * scale
            text(187, y+5, block, 13, MUTED, anchor="end")
            if exact > first:
                rect(first, y-1, exact-first, 2, "#9caeaf")
            key(exact, y, False)
            key(first, y, True)
            y += 18
        rect(36, y+2, 1088, 1, "#c6d1d2")
        y += 12
    text(36, height-49, "Only the changed class varies. No transition uses the Luau declaration transition = \"none\".", 16, MUTED)
    text(36, height-24, "Source  /  motion-route  ·  Times are ScreenCaptureKit callback entries in the guest. Physical scanout is unknown.", 15, MUTED)
    print("</g></svg>")


def key(x, y, first):
    if first:
        print(f'<circle cx="{x:.2f}" cy="{y}" r="3.5" fill="{POST}"/>')
    else:
        print(f'<circle cx="{x:.2f}" cy="{y}" r="6.5" fill="#f9faf8" stroke="{ORANGE}" stroke-width="2"/>')


if __name__ == "__main__":
    chart()
