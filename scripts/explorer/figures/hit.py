"""Place actual pick points inside the independently measured Relay name boxes."""
from pathlib import Path
import sys

from dispatch import DRAW, INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "relay"))
from test_visible import RAW, positions


def chart():
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1050" height="550" '
          'role="img" aria-labelledby="title desc"><title id="title">Two picks in Relay</title>'
          '<desc id="desc">Before and after filtering, the point sits inside the name box '
          'of the same conversation in both renderers. The labels are measured independently.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1050, 550, "#f8faf8")
    text(42, 44, "MOONFRAME    /    RELAY    /    260 PT", 16, POST, 700)
    text(42, 95, "Finding the same row after a search", 38, INK, 700)
    text(42, 132, "A point opens review. The host has to find the row again for undo.", 21, MUTED)
    text(42, 191, "Name bounds", 18, MUTED)
    text(210, 191, "Change layout", 21, INK, 700)
    text(633, 191, "Undo after filtering", 21, INK, 700)
    for host, y0 in (("GPUI", 220), ("Rune", 339)):
        points = positions(host, (RAW / f"visible-integrated/{host}.log").read_text())
        text(42, y0 + 54, host, 24, INK, 700)
        for stage, x0 in (("initial", 210), ("work", 633)):
            (left, top, w, h), x, y = points[260, "false", stage]
            rect(x0, y0, 4*w, 4*h, POST)
            print(f'<circle cx="{x0+4*(x-left)}" cy="{y0+4*(y-top)}" r="9" '
                  f'fill="{DRAW}" stroke="#fff" stroke-width="3"/>')
            text(x0+128, y0+36, f"Pick ({x}, {y})", 22, INK, 600)
            text(x0+128, y0+67, f"Top {top:g}  ·  Height {h:g}", 18, MUTED)
    rect(42, 463, 963, 1, "#c9d2d4")
    text(42, 498, "Bounds enlarged 4× and aligned by top left. Window coordinates in points.", 18, MUTED)
    text(42, 527, "The measured labels check the hit. They never identify the row for the client.", 18, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
