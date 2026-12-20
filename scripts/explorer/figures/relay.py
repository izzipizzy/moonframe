"""Draw measured boxes relative to the top of the name, one SVG unit per point."""
import csv
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text


def chart():
    with (Path(__file__).resolve().parents[1] / "relay/rows.csv").open() as stream:
        cases = [r for r in csv.DictReader(stream) if r["trace"] == "false"]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="580" '
          'role="img" aria-labelledby="title desc"><title id="title">Relay preview and live rows</title>'
          '<desc id="desc">Both hosts stacked the time at 260 points and kept it inline at 280 and 320. '
          'Boxes show label bounds after aligning each row on the name.</desc>'
          '<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1080, 580, "#f9faf8")
    text(40, 42, "MOONFRAME    /    RELAY    /    HEADLESS", 16, POST, 700)
    text(40, 93, "Where does the timestamp go?", 40, INK, 700)
    text(40, 131, "Preview and applied bounds coincide when aligned to the name. Only the narrow pane wraps.", 20)
    for x, label, color in ((40, "Name", INK), (155, "Timestamp", POST)):
        rect(x, 155, 18, 14, color)
        text(x + 26, 169, label, 18, MUTED)
    text(1035, 169, "Measured text boxes   /   points", 17, MUTED, anchor="end")
    for row in cases:
        width = int(row["width_pt"])
        x = {260: 124, 280: 438, 320: 756}[width]
        y = {"GPUI": 250, "Rune": 355}[row["host"]]
        if row["host"] == "GPUI":
            text(x, 222, f"{width} pt", 22, INK, 700)
        if width == 260:
            text(40, y + 28, row["host"], 20, INK, 700)
        rect(x, y - 11, width, 68, "#e7eeed")
        rect(x + float(row["name_x"]), y, float(row["name_w"]), float(row["name_h"]), INK)
        dy = float(row["time_dy"])
        rect(x + float(row["time_x"]), y + dy, float(row["time_w"]), float(row["time_h"]), POST)
        text(x, y + 80, f"Time starts {dy:g} pt lower", 16, MUTED)
    rect(40, 468, 1000, 1, "#c9d2d4")
    text(40, 507, "Both hosts restored the inline layout after a new search and selection.", 22, INK, 600)
    shifts = {r["host"]: float(r["header_delta_pt"]) for r in cases}
    text(40, 545, f"Static search moved the preview row up {shifts['GPUI']:g} pt on GPUI and "
         f"{shifts['Rune']:g} pt on Rune. Tracing did not change the boxes.", 18, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
