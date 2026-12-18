"""Plot each matched click in time order within its block. Output an SVG."""
from math import ceil
from pathlib import Path
import runpy

from dispatch import INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "frame-submit/report.py"
INPUT = "#a9bec8"
EVENT = "#11766c"
SEND = "#c4531a"
WAIT = "#76b1da"


def chart():
    groups = dict(runpy.run_path(str(REPORT))["groups"]())
    rows = [(name, block, data, groups[f"{host}-control"][block]["first_callback"])
            for host, name in (("gpui", "GPUI"), ("rune", "Rune"))
            for block, data in sorted(groups[f"{host}-tag"].items())]
    limit = 10 * ceil(max(max(control, t["first_callback"]) for _, _, t, control in rows) / 10000)
    scale = 585 / (1000 * limit)
    height = 368 + 36 * len(rows)
    print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="{height}" '
          f'viewBox="0 0 1160 {height}" role="img" aria-labelledby="title desc">')
    print('<title id="title">From a posted click to a changed buffer</title>'
          '<desc id="desc">Each row links an input and a Metal commit to a changed frame '
          'via a pixel tag. The tick marks an independent control launch.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, height, "#f9faf8")
    text(36, 41, "MOONFRAME   /   macOS GUEST   /   METAL", 14, POST, 700)
    text(1124, 41, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 90, "From a posted click to a changed buffer", 38, INK, 700)
    worst = max(t["dispatch_to_commit"] for _, _, t, _ in rows)
    text(36, 125, f"The longest interval from shell dispatch to Metal commit was {worst / 1000:.3f} ms across {len(rows)} tagged frames.", 19)
    for x, color, label in ((36, INPUT, "To mouse-down"), (215, EVENT, "To shell dispatch"),
                            (400, SEND, "To commit"), (540, WAIT, "To callback")):
        rect(x, 155, 16, 16, color)
        text(x + 24, 169, label, 16)
    rect(699, 151, 3, 23, INK)
    text(714, 169, "Separate control launch, callback without Metal probe", 16)
    text(36, 220, "Host", 15, MUTED)
    text(151, 220, "Block", 15, MUTED, anchor="end")
    for tick in range(0, limit + 1, 10):
        x = 177 + scale * 1000 * tick
        text(x, 220, f"{tick} ms", 14, MUTED, anchor="middle")
        rect(x, 232, 1, height-336, "#d5dfdf")
    for x, label in ((901, "Dispatch"), (1006, "Commit"), (1124, "Callback")):
        text(x, 220, label + " (ms)", 14, MUTED, 600, "end")
    y = 256
    previous = None
    for name, block, trial, control in rows:
        if previous != name:
            if previous:
                y += 12
                rect(36, y-25, 1088, 1, "#b1c3c6")
            text(36, y+5, name, 20, INK, 700)
            previous = name
        text(151, y+5, block, 16, MUTED, anchor="end")
        left = 0
        for key, color in (("post_to_down", INPUT), ("dispatch", EVENT),
                           ("commit", SEND), ("first_callback", WAIT)):
            right = trial[key]
            if right < left:
                raise ValueError(f"unexpected order at {key}")
            rect(177 + left * scale, y-8, (right-left)*scale, 16, color)
            left = right
        rect(176 + control * scale, y-12, 2, 24, INK)
        for x, key in ((901, "dispatch"), (1006, "commit"), (1124, "first_callback")):
            text(x, y+5, f'{trial[key]/1000:.3f}', 16, INK, 500, "end")
        y += 36
    text(36, height-55, "Each bar ends when ScreenCaptureKit delivers the first changed buffer. The columns use the same click as time zero.", 16, MUTED)
    text(36, height-28, "Source  /  frame-submit  ·  Separate processes in each block. Physical display timing remains unknown.", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
