"""Compare dispatch and one withheld display callback relative to mouse-up return."""
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "input-route/report.py"
SKIP = "#b54a1e"


def chart():
    groups = dict(runpy.run_path(str(REPORT))["groups"]())
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="818" '
          'viewBox="0 0 1160 818" role="img" aria-labelledby="title desc">')
    print('<title id="title">Does Rune wait for the next display tick?</title>'
          '<desc id="desc">Dispatch offsets from AppKit mouse-up return. '
          'In five of six interventions, Rune dispatched before the withheld tick.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 818, "#f9faf8")
    text(36, 39, "MOONFRAME   /   INPUT DELIVERY   /   MACOS GUEST", 14, POST, 700)
    text(1124, 39, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 85, "Does Rune wait for the next display tick?", 38, INK, 700)
    text(36, 120, "Zero marks the return from AppKit mouse-up. A negative time means the app dispatched during the call.", 18)
    text(36, 161, "Renderer and condition", 16, INK, 600)
    text(258, 161, "Block", 14, MUTED, anchor="end")
    text(1124, 161, "Median dispatch", 15, INK, 600, "end")
    for tick in (-5, 0, 10, 20, 30, 40, 50):
        x = 363 + tick * 11.5
        rect(x, 177, 1, 523, MUTED if tick == 0 else "#d4dfdf")
        text(x, 161, f"{tick} ms", 14, MUTED, anchor="middle")
    names = ("gpui-control", "gpui-trace", "rune-control", "rune-trace", "rune-fallback", "rune-skip")
    for i, name in enumerate(names):
        y = 184 + i * 88
        rows = groups[name]
        host, condition = name.split("-")
        text(36, y+26, "GPUI" if host == "gpui" else "Rune", 20, INK, 600)
        text(36, y+50, {"control": "Base hooks", "trace": "Trace", "fallback": "Fallback",
                        "skip": "Hold one tick"}[condition], 16, MUTED)
        values = [r["up_return_to_dispatch"]/1000 for r in rows.values()]
        text(1124, y+41, f"{median(values):+.2f} ms", 21, POST, 600, "end")
        for block, row in sorted(rows.items()):
            line = y + block * 13
            offset = row["up_return_to_dispatch"]
            x = 363 + offset * .0115
            text(258, line+4, block, 12, MUTED, anchor="end")
            if condition == "skip":
                withheld = 363 + (offset - row["withheld_to_dispatch"]) * .0115
                rect(min(withheld, x), line-1, abs(x-withheld), 2, "#c7af9b")
                rect(withheld-2, line-5, 4, 10, SKIP)
            print(f'<circle cx="{x}" cy="{line}" r="4" fill="{POST}"/>')
        rect(36, y+76, 1088, 1, "#d4dfdf")
    rect(36, 731, 4, 14, SKIP)
    text(52, 744, "Withheld tick", 16, SKIP, 600)
    text(206, 744, "In five of six blocks, dispatch (teal dot) came before the tick we withheld.", 17)
    text(36, 783, "Source  /  input-route  ·  36 fresh launches under variable load. These timings end before rendering and display.", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
