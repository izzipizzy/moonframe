"""Render click stages in block order from the verified guest traces."""
from math import ceil
from pathlib import Path
import runpy

from dispatch import DRAW, INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "event-delivery/report.py"
SERIES = (("gpui", "GPUI"), ("rune", "Rune"))
STAGES = (
    ("post_to_down", POST, "Posted to AppKit mouse-down"),
    ("down_to_dispatch", "#7862a5", "Mouse-down to Luau dispatch"),
    ("dispatch_to_first", DRAW, "Dispatch to visible change"),
)


def chart():
    data = dict(runpy.run_path(str(REPORT))["groups"]())
    cases = [(host, title, wait, block, row)
             for wait in ("now", "later") for host, title in SERIES
             for block, row in sorted(data[f"{host}-{wait}"].items())]
    peak = max(cases, key=lambda case: case[-1]["first"])
    limit = ceil(peak[-1]["first"] / 200000) * 200
    step = 525 / (limit * 1000)
    height = 350 + 24 * len(cases)
    print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="{height}" '
          f'viewBox="0 0 1160 {height}" role="img" aria-labelledby="title desc">')
    print('<title id="title">Where a click waited</title>'
          '<desc id="desc">Each row starts at a posted click and ends at the first visible '
          'change. Milliseconds in the macOS guest. Numeric columns show all three stages.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, height, "#f9faf8")
    text(36, 37, "MOONFRAME   /   macOS GUEST", 14, POST, 700)
    text(1124, 37, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 83, "Where a click waited", 38, INK, 700)
    gpui, rune = (max((r for h, _, _, _, r in cases if h == host), key=lambda r: r["first"])
                  for host, _ in SERIES)
    text(36, 119, f'On the slowest clicks, Rune spent {rune["post_to_down"]/rune["first"]:.0%} before '
         f'AppKit mouse-down and GPUI spent {gpui["dispatch_to_first"]/gpui["first"]:.0%} after Luau dispatch.', 19)
    for x, (_, color, label) in zip((36, 363, 717), STAGES):
        rect(x, 145, 16, 13, color)
        text(x+24, 158, label, 16)
    text(36, 203, "Build / wait", 15, MUTED)
    text(178, 203, "Block", 15, MUTED, anchor="end")
    for col, heading in enumerate(("To app", "To Luau", "To pixels", "Total ms")):
        text(825+98*col, 203, heading, 15, MUTED, 600, "end")
    for tick in range(6):
        x = 202 + 105*tick
        text(x, 203, tick*limit//5, 14, MUTED, anchor="middle")
        rect(x, 213, 1, height-294, "#d5dfdf")
    top, previous = 225, None
    for host, title, wait, block, row in cases:
        if previous != (host, wait):
            if previous is not None:
                top += 16
            text(36, top+15, title, 20, INK, 700)
            text(36, top+38, "No wait" if wait == "now" else "1 s wait", 15, MUTED)
            previous = host, wait
        text(178, top+12, block, 14, MUTED, anchor="end")
        elapsed = 0
        for col, (metric, color, _) in enumerate(STAGES):
            us = row[metric]
            if us < 0:
                raise ValueError("unexpected negative stage")
            rect(202 + elapsed * step, top, us * step, 14, color)
            text(825+98*col, top+12, f"{us/1000:.1f}", 15, INK, anchor="end")
            elapsed += us
        if abs(elapsed-row["first"]) > 0.01:
            raise ValueError("stage boundaries disagree")
        text(1119, top+12, f"{elapsed/1000:.1f}", 15, INK, 700, "end")
        top += 24
    text(36, height-55, "The clock starts after any requested wait. Host load varied. Only instrumented trials have AppKit timestamps.", 16, MUTED)
    text(36, height-27, "Source  /  event-delivery · matched blocks · see report for rejected display timestamps and uninstrumented controls", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
