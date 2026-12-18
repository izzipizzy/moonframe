"""One bar per process in the four matched motion-off trials."""
import csv
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text


def chart():
    source = Path(__file__).resolve().parents[1] / "raw/notify/windows.csv"
    with source.open() as stream:
        values = {(int(r["launch"]), r["version"]): int(r["between"])
                  for r in csv.DictReader(stream) if r["speed"] == "0"}
    totals = [sum(v for (_, arm), v in values.items() if arm == name) for name in ("before", "after")]
    saving = 100 * (1 - totals[1] / totals[0])
    print('<svg xmlns="http://www.w3.org/2000/svg" width="840" height="642" '
          'role="img" aria-labelledby="title desc"><title id="title">Rune with motion disabled</title>'
          '<desc id="desc">Metal commits between clicks for four pairs of fresh windows.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 840, 642, "#f9faf8")
    text(34, 42, "MOONFRAME   /   RUNE   /   MOTION OFF", 16, POST, 700)
    text(34, 96, f"{saving:.0f}% fewer submissions between clicks", 36, INK, 700)
    text(34, 134, f"{totals[0]} before, {totals[1]} after. The main window skips one redundant wake.", 21)
    colors = ("#687992", POST)
    for i, label in enumerate(("Original", "Revised")):
        x = 161 + i*162
        rect(x, 168, 22, 14, colors[i])
        text(x+31, 182, label, 18, INK, 600)
    for i, launch in enumerate(sorted(set(n for n, _ in values))):
        y = 211 + i*83
        rect(34, y-9, 772, 1, "#d0dadb")
        text(34, y+33, f"Pair {i+1}", 20, INK, 600)
        for j, name in enumerate(("before", "after")):
            count = values[launch, name]
            rect(161, y+30*j, count*12, 22, colors[j])
            text(172+count*12, y+18+30*j, str(count), 19, INK, 600)
    rect(34, 535, 772, 1, "#d0dadb")
    text(34, 571, "24 intervals per window, from a witnessed color change to the next click.", 20)
    text(34, 606, "macOS VM  /  Metal commits only. Visible latency remains unmeasured.", 18, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
