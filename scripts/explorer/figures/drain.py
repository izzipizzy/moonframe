"""Show event order and the boundary between guest observations and Rune tests."""
from csv import DictReader
from pathlib import Path
import runpy

from dispatch import INK, MUTED, POST, rect, text

KIT = Path(__file__).resolve().parents[1]


def chart():
    totals = runpy.run_path(str(KIT / "input-drain/report.py"))["groups"]()
    with (KIT / "input-restart/matched.csv").open() as f:
        delay, = [r for r in DictReader(f)
                  if r["comparison"] == "rune-gate-short-minus-rune-trace-short"
                  and r["metric"] == "up_return_to_dispatch"]
    advance = -float(delay["median"]) / 1000
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="612" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Can a button respond while the display waits?</title>'
          '<desc id="desc">The candidate handles one eligible press during a display link '
          'restart. Drawing still waits for the next opportunity. This diagram shows order only.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1080, 612, "#f9faf8")
    text(40, 38, "MOONFRAME   /   RUNE   /   DISPLAY LINK RESTART", 14, POST, 700)
    text(38, 86, "Can a button respond while the display waits?", 38, INK, 700)
    text(40, 123, "A short click wakes a stopped display link. The first opportunity says to wait.", 18)
    text(40, 180, "Handler order", 21, INK, 700)
    text(1040, 180, "Schematic   ·   no time scale", 16, MUTED, anchor="end")
    text(422, 220, "Restart returns Wait", 17, MUTED, 600, "middle")
    text(835, 220, "Next admitted tick", 17, MUTED, 600, "middle")
    for i, (title, left, right) in enumerate((
        ("Original", "Press stays queued", "Poll, handle press, commit"),
        ("Eligible release", "Poll and handle press once", "Commit the result"),
        ("Mixed input", "Queue stays intact", "Poll, process queue in order, commit"),
    )):
        y = 234+i*54
        text(40, y+28, title, 18, INK, 600)
        for j, label in enumerate((left, right)):
            active = i == 1
            x = 225 + j*413
            rect(x, y, 394, 43, "#daeeea" if active else "#e9efef")
            text(x+197, y+28, label, 17, POST if active else INK, 600 if active else 400, "middle")
    text(40, 432, "Two different experiments", 21, INK, 700)
    text(40, 470, "Prior guest run", 17, MUTED, 600)
    text(225, 470, f"A forced start failure advanced dispatch by {advance:.2f} ms across {delay['n']} matched pairs (median).", 17)
    text(225, 496, "That shortcut also changed frame spacing. It is absent from the candidate.", 17)
    text(40, 536, "Runtime tests", 17, MUTED, 600)
    text(225, 536, f"{totals['control']} existing checks and {totals['new']} new checks passed on the patched runtime.", 17)
    text(225, 562, "The timing of a visible response in a real window remains unmeasured.", 17)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
