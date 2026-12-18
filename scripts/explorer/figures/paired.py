"""Show the effect of traversal order separately from duplicate-read controls."""
from collections import defaultdict
from csv import DictReader
from math import ceil
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/reader-paired"
RULE = "#d5e0e1"


def effects():
    groups = defaultdict(lambda: defaultdict(list))
    for source, key in (("samples.csv", "reduction_pct"), ("controls.csv", "second_reduction_pct")):
        with (RAW / source).open() as file:
            for row in DictReader(file):
                if row["phase"] != "warm":
                    continue
                group = row["order"]
                process = row["process"]
                groups[group][process].append(float(row[key]))
                if source == "samples.csv":
                    groups["mixed"][process].append(float(row[key]))
    if set(groups) != {"mixed", "AB", "BA", "AA", "BB"} or groups["AB"].keys() != groups["BA"].keys():
        raise ValueError("unbalanced reader controls")
    return {order: [median(sample) for sample in runs.values()] for order, runs in groups.items()}


def chart():
    groups = effects()
    limit = max(5, 5*ceil(max(abs(v) for row in groups.values() for v in row)/5))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="766" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Does the Luau reader benefit from going second?</title>'
          '<desc id="desc">Each dot is a process median for warm draws. The upper rows '
          'compare traversal code. The lower rows repeat one traversal twice.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 766, "#f9faf8")
    text(40, 38, "MOONFRAME / LUAU / SAME PROCESS", 14, POST, 700)
    text(38, 86, "Does going second help the reader?", 37, INK, 700)
    text(40, 122, "Two traversals of the same Luau value per draw. Each dot is one process median across warm draws.", 17)
    text(40, 179, "Time saved by the new reader", 21, INK, 700)
    text(1060, 179, "Positive values favor the new reader", 16, MUTED, 400, "end")
    for top, bottom in ((234, 430), (534, 668)):
        for i in (-1, 0, 1):
            x = 606 + i*292
            rect(x, top, 1, bottom-top, MUTED if i == 0 else RULE)
            text(x, top-11, f"{i*limit:+}%" if i else "0%", 15, MUTED, 400, "middle")
        text(1060, top-11, "Median", 15, MUTED, 600, "end")
    text(40, 482, "Time saved by going second", 21, INK, 700)
    text(1060, 482, "Same reader twice, second read compared with first", 16, MUTED, 400, "end")
    for key, label, y in (
        ("mixed", "Both orders", 265),
        ("AB", "Previous first", 332),
        ("BA", "New first", 399),
        ("AA", "Previous twice", 566),
        ("BB", "New twice", 634),
    ):
        values = groups[key]
        text(40, y+6, label, 18, INK, 500)
        text(256, y+6, f"n = {len(values)}", 15, MUTED, 400, "end")
        rect(314, y, 584, 1, RULE)
        for j, value in enumerate(values):
            x = 606 + 292*value/limit
            dy = 47*((j+.5)/len(values)-.5)
            color = POST if value >= 0 else "#b35a33"
            print(f'<circle cx="{x:.2f}" cy="{y+dy:.2f}" r="4.3" fill="{color}" stroke="white"/>')
        text(1060, y+6, f"{median(values):+.2f}%", 19, INK, 600, "end")
    rect(40, 691, 1020, 1, RULE)
    text(40, 731, "The first three rows reuse the same launches. The controls ran separately. Timings exclude view creation and display.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
