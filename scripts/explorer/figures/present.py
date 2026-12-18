"""Paired submission times on the macOS guest. Each row is one Luau state."""
import csv
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

GPUI = "#a54622"


def chart():
    with (Path(__file__).resolve().parents[1] / "raw/reader-present/pairs.csv").open() as f:
        rows = list(csv.DictReader(f))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="790" height="805" '
          'role="img" aria-labelledby="title desc"><title id="title">Time to submit a changed frame</title>'
          '<desc id="desc">Lines join the two hosts for each matching state, grouped by launch.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 790, 805, "#f9faf8")
    text(35, 45, "MOONFRAME   /   MACOS VM   /   32 PAIRED STATES", 16, POST, 700)
    text(34, 94, "When did Metal get the new state?", 38, INK, 700)
    text(35, 135, "Time from the end of the Luau read to the first matching commit.", 21)
    for i, (host, name, color) in enumerate((("rune", "Rune", POST), ("gpui", "GPUI", GPUI))):
        x = 35 + i*357
        rect(x, 166, 17, 17, color)
        value = median(float(row[host+"_read_commit_us"]) for row in rows)/1000
        text(x+28, 182, f"{name}    {value:.2f} ms median", 22, color, 600)
    for n in range(0, 51, 10):
        x = 147+n*11.5
        text(x, 232, f"{n} ms", 17, MUTED, 400, "middle")
        rect(x, 244, 1, 449, "#dae2e1")
    for i, row in enumerate(rows):
        launch, draw = int(row["launch"]), int(row["draw"])
        if (launch, draw) != (i//8+1, i%8+4):
            raise ValueError("unexpected state order")
        y = 258+(launch-1)*114+(draw-4)*12
        if draw == 4:
            text(35, y+49, f"Pair {launch}", 19, MUTED, 500)
        a, b = [147+11.5*float(row[host+"_read_commit_us"])/1000 for host in ("rune","gpui")]
        rect(min(a,b), y-1, abs(a-b), 2, "#b9c8c9")
        for x, color in ((a,POST), (b,GPUI)):
            print(f'<circle cx="{x:.2f}" cy="{y}" r="4.6" fill="{color}"/>')
    rect(35, 708, 720, 1, "#c9d2d4")
    text(35, 745, "Each line joins the same state in two launches. Host order varied.", 20)
    text(35, 779, "The VM supplied no usable display times. Actual visibility is unknown.", 19, INK, 600)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
