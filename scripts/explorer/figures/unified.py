"""Compare ordinary GPUI selection in eight pairs per run, with the picker idle."""
import csv
from pathlib import Path
from statistics import median

from dispatch import DRAW, INK, MUTED, POST, rect, text

raw = Path(__file__).resolve().parents[1] / "raw/unified-integrated"


def differences(suffix):
    with (raw / f"clicks{suffix}.csv").open() as f:
        rows = list(csv.DictReader(f))
    for i in range(8):
        def center(arm):
            return median(int(row["us"]) for row in rows if int(row["block"]) == i
                          and row["arm"] == arm and int(row["click"]) >= 4)
        yield (center("unified") - center("previous")) / 1000


print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="630" '
      'role="img" aria-labelledby="title"><title id="title">GPUI ordinary row clicks '
      'before and after adding the layout picker</title><g font-family="Helvetica Neue, Arial, sans-serif">')
rect(0, 0, 1100, 630, "#f9faf8")
text(40, 44, "MOONFRAME   /   LIVE STUDIO                                      GPUI   ·   DEBUG   ·   HEADLESS", 15, POST, 700)
text(39, 98, "Does an idle picker slow down a click?", 39, INK, 700)
text(40, 137, "Each dot compares two launches. Negative values favor the new Luau shell.", 20, MUTED)
text(40, 188, "RUN", 14, MUTED, 700)
text(545, 188, "NEW MINUS PREVIOUS   /   MS", 14, MUTED, 700, "middle")
text(1057, 188, "MEDIAN", 14, MUTED, 700, "end")
for tick in (-1, -0.5, 0, 0.5, 1):
    x = 530 + 290 * tick
    rect(x, 207, 2 if not tick else 1, 298, MUTED if not tick else "#cdd9dc")
    text(x, 529, f"{tick:g}", 16, MUTED, 400, "middle")
for i, (label, suffix) in enumerate((("Pilot", "-pilot"), ("During lint", "-lint"),
                                     ("Final", ""), ("Repeat", "-repeat"))):
    y = 244 + 74 * i
    text(40, y + 6, label, 20, INK, 600)
    values = list(differences(suffix))
    rect(530 + 290 * min(values), y, 290 * (max(values) - min(values)), 1, "#afbec2")
    for j, delta in enumerate(values):
        print(f'<circle cx="{530 + delta * 290}" cy="{y + 5 * (j - 3.5)}" r="5" fill="{POST}"/>')
    rect(528 + median(values) * 290, y - 25, 4, 50, DRAW)
    text(1057, y + 7, f"{median(values):+.5f}".rstrip("0"), 21, INK, 600, "end")
text(40, 575, "Each pair compares two medians of 24 alternating thread opens after four warm-ups.", 18)
text(40, 603, "Pointer dispatch through a forced draw. No display timing. The final two runs disagree on direction.", 17, MUTED)
print("</g></svg>")
