"""Reconstruct Rune's disabled button from actual AccessKit hit tests."""
from pathlib import Path
import re

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/native-boundaries"


def sample(file, arm):
    part = (RAW / file).read_text().split("ARM " + arm + "\n")[1].split("ARM ")[0]
    # The button-only probe stopped after the first disabled-state failure.
    case = part.split("CONSUMER online=false ", 1)
    button = re.search(r"bounds=Rect .*?x1: ([\d.]+)", case[1])
    label = re.search(r"DEEPEST 81 .*?Label, Some\(Rect \{ x0: ([\d.]+),.*?x1: ([\d.]+)", case[0])
    hits = dict(re.findall(r"hit([\d.]+)=(true|false)", case[1].splitlines()[0]))
    if not button or not label or hits["81"] != "true":
        raise ValueError(f"unexpected button or label at 81 in {file}")
    return float(button[1]), float(label[1]), float(label[2]), hits["83"] == "true"


def chart():
    rows = [
        ("Original", sample("rune-pair.log", "original")),
        ("Button clipped", sample("rune-button-only.log", "clipped")),
        ("Both clipped", sample("rune-pair.log", "clipped")),
    ]
    edge = rows[-1][1][0]
    if edge != 82 or rows[0][1][0] != 160:
        raise ValueError("fixture dimensions changed")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="560" '
          'viewBox="0 0 1160 560" role="img" aria-labelledby="title desc">')
    print('<title id="title">Why Rune reported a hit outside the button</title>'
          '<desc id="desc">Rune label and button bounds, with the AccessKit result at '
          '83 points, one point outside the visible region.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 560, "#f9faf8")
    text(38, 41, "MOONFRAME   /   RUNE   /   ACCESSKIT", 14, POST, 700)
    text(1120, 41, "16 DEC 2026", 14, MUTED, 700, "end")
    text(36, 87, "Why Rune reported a hit outside the button", 36, INK, 700)
    text(38, 122, "The label extended past the right edge. A hit on the label still counted as a hit on its parent button.", 19, MUTED)
    x, step = 290, 4
    right = x + edge * step
    rect(right, 184, step * (160-edge), 295, "#f7e9df")
    rect(right-1, 184, 2, 295, "#b65a2c")
    for pos, name in [(0, "0 pt"), (edge, "Clip at 82 pt"), (160, "160 pt")]:
        text(x+pos*step, 174, name, 16, MUTED, 600, "middle")
    text(1047, 174, "At 83 pt", 16, INK, 700, "middle")
    for n, (heading, (button, start, end, hit)) in enumerate(rows):
        y = 205 + n*100
        text(38, y+31, heading, 21, INK, 600)
        for dy, title, left, last, color in [(0, "Button", 0, button, INK), (30, "Label", start, end, POST)]:
            text(273, y+dy+16, title, 16, MUTED, 500, "end")
            rect(x+step*left, y+dy, step*(last-left), 21, color)
            text(x+step*(last+left)/2, y+dy+16, f"{left:g} to {last:g}", 15, "white", 600, "middle")
        text(1047, y+31, "Hit" if hit else "Miss", 22, "#a4451a" if hit else POST, 700, "middle")
    text(38, 519, "Horizontal bounds in points, disabled Synchronize control. The shaded area lies outside the visible row.", 16, MUTED)
    text(38, 544, "Source  /  native-boundaries · renderer trees at 1× · separate macOS accessibility validation still needed", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
