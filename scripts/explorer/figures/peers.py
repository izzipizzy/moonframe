"""Render the checked main-window sends separately from other broadcasts."""
import csv
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text


def chart():
    with (Path(__file__).resolve().parents[1] / "notify-peers/events.csv").open() as stream:
        events = list(csv.DictReader(stream))
    clean = [e for e in events if e["source"] == "shell" and e["kind"] == "send"]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="790" height="590" '
          'role="img" aria-labelledby="title desc"><title id="title">Two Rune windows</title>'
          '<desc id="desc">Metal commits after eight local sends per build, split by window.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 790, 590, "#f9faf8")
    text(35, 44, "MOONFRAME   /   RUNE   /   TWO WINDOWS", 16, POST, 700)
    text(34, 96, "Did the second window keep up?", 38, INK, 700)
    text(35, 136, "Eight sends from the main window per build, across two launches.", 21)
    text(35, 169, "Each bar counts Metal commits during those sends.", 21)
    for i, (name, key) in enumerate((("Main window", "main"), ("Second window", "peer"))):
        top = 225 + i*155
        text(35, top, name, 24, INK, 700)
        for j, (arm, label, color) in enumerate((("before", "Original", MUTED), ("after", "Revised", POST))):
            rows = [r for r in clean if r["arm"] == arm]
            if len(rows) != 8 or any(r[key+"_updates"] != "1" for r in rows):
                raise ValueError("missing window update")
            count = sum(int(r[key+"_commits"]) for r in rows)
            width = count*16
            y = top + 20 + j*42
            text(35, y+21, label, 20, color, 500)
            rect(155, y, width, 28, color)
            text(169+width, y+22, count, 21, color, 700)
    rect(35, 505, 720, 1, "#c9d2d4")
    text(35, 539, "Both windows produced the expected color on every send.", 22, INK, 600)
    text(35, 571, "macOS VM. A completed drawable gives no time for display scanout.", 18, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
