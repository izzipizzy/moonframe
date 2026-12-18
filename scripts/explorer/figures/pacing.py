"""Plot paired Rune routes from raw guest traces, with time in milliseconds."""
from math import log10
from pathlib import Path
import runpy

from dispatch import INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "input-pacing/report.py"
LATE = "#b44415"
RULE = "#ccd8d9"


def chart():
    rows = [(meta, m, detail) for meta, m, detail in runpy.run_path(str(REPORT))["trials"]()
            if meta["block"] >= 0 and meta["condition"].startswith(("rune-trace-", "rune-skip-"))]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="676" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">When did Rune send the click?</title>'
          '<desc id="desc">Seven sends after a forwarded tick, all with a recent submission. '
          'The other twenty-five sends preceded the tick.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1120, 676, "#f9faf8")
    text(40, 38, "MOONFRAME   /   RUNE   /   32 GUEST LAUNCHES", 14, POST, 700)
    text(38, 84, "When did Rune send the click?", 38, INK, 700)
    text(40, 119, "Each mark is one launch. Color shows when the shell dispatched the message relative to the next forwarded tick.", 17)
    text(40, 160, "Mouse-up return to dispatch  ·  ms", 16, INK, 600)
    for i, (title, color) in enumerate((("Before tick", POST), ("After tick", LATE))):
        rect(595+i*139, 147, 13, 13, color)
        text(617+i*139, 160, title, 16)
    text(868, 160, "● Trace     ◆ Skip one tick", 16)

    def x(ms):
        return round(76 + log10(ms/10) * 494, 2)

    def y(ms):
        return round(543 - ms * 6.65, 2)

    rect(x(10), y(53), x(25)-x(10), y(0)-y(53), "#f9ede2")
    for tick in range(0, 51, 10):
        rect(x(10), y(tick), x(1000)-x(10), 1, RULE)
        text(62, y(tick)+5, tick, 15, MUTED, anchor="end")
    for tick in (10, 25, 50, 100, 250, 500, 1000):
        rect(x(tick), y(53), 1, y(0)-y(53), LATE if tick == 25 else RULE)
        text(x(tick), 569, f"{tick:,}", 15, MUTED, anchor="middle")
    text(92, 226, "Under 25 ms", 16, LATE, 600)
    for meta, m, detail in rows:
        a, b = x(m["prev_submit_age"]/1000), y(m["up_return_to_dispatch"]/1000)
        color = LATE if detail["tick_before_dispatch"] else POST
        print(f'<g fill="{color}" stroke="#fff" stroke-width="1.2" opacity=".85">'
              f'<title>{meta["condition"]} · block {meta["block"]}</title>')
        if "skip" in meta["condition"]:
            print(f'<rect x="{a-5}" y="{b-5}" width="10" height="10" transform="rotate(45 {a} {b})"/>')
        else:
            print(f'<circle cx="{a}" cy="{b}" r="6"/>')
        print('</g>')
    text(570, 603, "Time since previous submission at mouse-up  ·  ms, log scale", 17, INK, 600, "middle")
    text(40, 647, "25 ms marks 1.5 guest refresh periods. The groups were observed under variable load. Nearby marks overlap.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
