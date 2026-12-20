"""Show counts after the final color witness in both motion sessions."""
from pathlib import Path
import sys

from dispatch import INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from controlled import HERE, motion_windows


def chart():
    sessions = [motion_windows(HERE / "raw" / name / "samples.csv")
                for name in ("reader-motion", "reader-instant")]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="900" height="580" '
          'role="img" aria-labelledby="title desc"><title id="title">After the last click</title>'
          '<desc id="desc">Each bar adds the Metal commits observed after the final '
          'color change across four launches. The numbers show each launch.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 900, 580, "#f9faf8")
    text(38, 46, "MOONFRAME / MOTION", 17, POST, 700)
    text(36, 96, "What kept drawing after the last click?", 38, INK, 700)
    text(38, 134, "Metal commits after the observer verified the new color, summed over four windows.", 20)
    for i, (host, speed, label) in enumerate((("rune", 0, "Rune · off"), ("rune", 1, "Rune · on"),
                                             ("gpui", 0, "GPUI · off"), ("gpui", 1, "GPUI · on"))):
        y = 192 + i*84
        rect(38, y-29, 824, 1, "#d7e0e1")
        text(38, y+15, label, 22, INK, 700)
        for j, (name, color) in enumerate((("Before", MUTED), ("After", POST))):
            counts = sessions[j][host, speed, "tail"]
            total = sum(counts)
            yy = y+32*j
            text(188, yy, name, 19, color, 600)
            rect(267, yy-16, 330, 17, "#e5ecec")
            rect(267, yy-16, total*3.75, 17, color)
            text(647, yy, total, 22, color, 700, "end")
            text(858, yy, "  /  ".join(map(str, counts)), 19, MUTED, 400, "end")
    rect(38, 499, 824, 1, "#d7e0e1")
    text(38, 532, "Only the Rune binary changed. The guest paused for at least 1.2 seconds.", 19)
    text(38, 560, "Off and on use Luau animation speeds 0 and 1. Counts measure submissions.", 19, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
