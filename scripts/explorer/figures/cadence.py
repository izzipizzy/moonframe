"""Compare both sides of the animation guard without mixing kinds of work."""
import csv
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/notify-repeat"
ORANGE = "#ac431d"


def chart():
    with (RAW / "windows.csv").open() as stream:
        rows = list(csv.DictReader(stream))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="850" height="730" '
          'role="img" aria-labelledby="title desc"><title id="title">Rune submissions between clicks</title>'
          '<desc id="desc">Change in each matched pair at equal observation time, with and '
          'without motion.</desc><g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 850, 730, "#f9faf8")
    text(35, 43, "MOONFRAME   /   RUNE   /   TWO RUNS", 16, POST, 700)
    text(34, 92, "What changed with motion on?", 38, INK, 700)
    text(35, 131, "Each bar shows the change in Metal submissions for one pair of windows.", 20)
    text(35, 163, "We matched the observation time after each of 24 color changes.", 20)
    for col, speed in enumerate(("0", "1")):
        origin = 304 + col*345
        scale = 9
        text(39 + col*400, 219, "Motion off" if col == 0 else "Motion on", 25, INK, 700)
        for n in ((-25, -15, -5, 0) if col == 0 else (-15, -5, 0, 10, 15)):
            x = origin+scale*n
            text(x, 256, f"{n:+d}" if n else "0", 16, MUTED, 500, "middle")
            rect(x, 269, 1, 312, INK if not n else "#d5dddf")
        for run, name in enumerate(("original", "repeat")):
            pairs = {}
            for row in rows:
                if row["run"] == name and row["speed"] == speed:
                    pairs.setdefault(row["launch"], {})[row["version"]] = int(row["matched"])
            for i, values in enumerate(pairs.values()):
                y = 290 + i*34 + run*164
                delta = values["after"] - values["before"]
                end = origin + delta*scale
                color = POST if delta < 0 else ORANGE
                rect(min(origin, end), y-9, abs(delta)*scale, 18, color)
                text(end+(-6 if delta < 0 else 6), y+6, f"{delta:+d}", 16, color, 600,
                     "end" if delta < 0 else "start")
    for y in (424, 592):
        rect(35, y, 780, 1, "#c9d2d4")
    text(35, 632, "Top four pairs per panel are the first run. Bottom four are the repeat.", 19)
    text(35, 666, "Fewer submissions in all eight motion-off pairs. More in seven with motion on.", 19, INK, 600)
    text(35, 699, "macOS VM. Counts alone cannot tell us whether an animation looked smoother.", 18, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
