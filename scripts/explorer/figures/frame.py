"""Plot both clocks for each changed frame, including unhooked control launches."""
from math import ceil
from pathlib import Path
import runpy

from dispatch import INK, MUTED, POST, rect, text

ROOT = Path(__file__).resolve().parents[1]
ORANGE = "#c6571b"


def dot(x, y, color):
    print(f'<circle cx="{x:.2f}" cy="{y}" r="5" fill="{color}"/>')


def chart():
    report = runpy.run_path(str(ROOT / "frame-delivery/report.py"))
    data = dict(report["groups"]())
    groups = [
        (label, mode, sorted(data[f"{host}-{variant}"].items()))
        for variant, mode in (("now", "Hook on"), ("control", "Hook off"))
        for host, label in (("gpui", "GPUI"), ("rune", "Rune"))
    ]
    samples = [row for _, _, rows in groups for _, row in rows]
    early = sum(s["first_callback"] < s["first"] for s in samples)
    limit = 25 * ceil(max(max(s["first_callback"], s["first"]) for s in samples) / 25000)
    scale = 540 / (limit * 1000)
    height = 352 + len(samples)*24
    print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="{height}" '
          f'viewBox="0 0 1160 {height}" role="img" aria-labelledby="title desc">')
    print('<title id="title">Two timestamps for the same frame</title>'
          '<desc id="desc">Each row shows a posted click to the guest display timestamp '
          'and callback entry of the first changed frame in milliseconds. '
          'A negative gap means the callback came first.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, height, "#f9faf8")
    text(36, 38, "MOONFRAME   /   macOS GUEST   /   SCREENCAPTUREKIT", 14, POST, 700)
    text(1124, 38, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 86, "Two timestamps for the same frame", 38, INK, 700)
    text(36, 121, f"In {early} of {len(samples)} launches, the capture callback began before the display time recorded for that frame.", 19)
    dot(41, 154, POST)
    text(57, 159, "Display time", 16)
    rect(215, 149, 10, 10, ORANGE)
    text(237, 159, "Callback entry", 16)
    text(1120, 159, "Gap = callback minus display", 16, MUTED, 500, "end")
    text(36, 203, "AppKit hook", 15, MUTED)
    text(165, 203, "Block", 15, MUTED, anchor="end")
    for tick in range(6):
        x = 195 + 108*tick
        text(x, 203, f"{tick*limit//5} ms", 14, MUTED, anchor="middle")
        rect(x, 214, 1, height-294, "#d5dfdf")
    for x, label in zip((883, 1004, 1120), ("Display", "Callback", "Gap (ms)")):
        text(x, 203, label, 15, MUTED, 600, "end")
    y = 231
    for host, mode, rows in groups:
        text(36, y+5, host, 20, INK, 700)
        text(36, y+29, mode, 15, MUTED)
        for block, row in rows:
            a, b = row["first"], row["first_callback"]
            if b-a != row["display_to_callback"] or min(a, b) < 0:
                raise ValueError("inconsistent frame times")
            text(165, y+5, block, 15, MUTED, anchor="end")
            rect(195+min(a,b)*scale, y-1, abs(a-b)*scale, 2, MUTED)
            dot(195+a*scale, y-3, POST)
            rect(190+b*scale, y-2, 10, 10, ORANGE)
            text(883, y+5, f"{a/1000:.2f}", 15, INK, anchor="end")
            text(1004, y+5, f"{b/1000:.2f}", 15, INK, anchor="end")
            text(1120, y+5, f"{(b-a)/1000:+.2f}", 15, ORANGE if b<a else INK, 600, "end")
            y += 24
        y += 16
    text(36, height-53, "Each row begins at a posted click and uses the first changed sample. Controls omit the AppKit event hook.", 16, MUTED)
    text(36, height-26, "Source  /  frame-delivery  ·  Both timestamps come from the guest. Physical display timing remains unknown.", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
