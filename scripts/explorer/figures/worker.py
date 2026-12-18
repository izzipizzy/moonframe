"""Plot individual preview waits independently of overlapping draw measurements."""
from csv import DictReader
from math import ceil
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/replay-stages"
RULE = "#d3dede"
ARMS = ("serial", "paired")
STAGES = (
    ("baseline", "Original draw"),
    ("candidate", "Proposed draw"),
    ("predicate", "Review predicate"),
)


def groups():
    with (RAW / "samples.csv").open() as f:
        rows = list(DictReader(f))
    if {row["arm"] for row in rows} != set(ARMS):
        raise ValueError("unexpected worker modes")
    return [[row for row in rows if row["arm"] == arm] for arm in ARMS]


def series(sample, metric):
    return [float(row[metric + "_us"]) / 1000 for row in sample]


def chart():
    samples = groups()
    total = [series(group, "reply") for group in samples]
    step = 5 * ceil(max(map(max, total)) / 25)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="688" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">What changes when two workers share a review?</title>'
          '<desc id="desc">Each dot measures a whole preview. The table separates '
          'elapsed time from the sum of individual draw durations.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 688, "#f9faf8")
    text(40, 38, "MOONFRAME   /   LUAU   /   RELEASE WORKER EXPERIMENT", 14, POST, 700)
    text(38, 86, "What changes when two workers share a review?", 36, INK, 700)
    text(40, 121, "Four consumers of the same component, each with 96 rows. Every review checks the original and proposed views.", 17)
    text(40, 173, "Time to a preview reply", 22, INK, 700)
    text(1060, 173, f"One dot per preview   ·   {len(total[0])} per mode", 16, MUTED, anchor="end")
    for i in range(6):
        x = 222 + 138*i
        rect(x, 222, 1, 112, RULE)
        text(x, 210, f"{i*step} ms", 15, MUTED, anchor="middle")
    text(1060, 210, "Median", 15, MUTED, 600, "end")
    for i, (label, values) in enumerate(zip(("Serial", "One helper"), total)):
        y = 249 + 58*i
        color = (MUTED, POST)[i]
        text(40, y+6, label, 19, color, 600)
        rect(222, y, 690, 1, RULE)
        for j, value in enumerate(values):
            x = 222 + 138*value/step
            dy = 34*((j+.5)/len(values)-.5)
            print(f'<circle cx="{x:.2f}" cy="{y+dy:.2f}" r="5" fill="{color}" stroke="white"/>')
        text(1060, y+6, f"{median(values):.2f} ms", 20, color, 600, "end")
    text(40, 383, "Inside the worker", 22, INK, 700)
    text(1060, 383, "Median per preview", 16, MUTED, anchor="end")
    for x, label in ((830, "Serial"), (1060, "One helper")):
        text(x, 419, label, 16, MUTED, 600, "end")
    for i, (metric, title) in enumerate((*STAGES, ("replay", "Worker elapsed time"))):
        y = 453 + 41*i
        rect(40, y-25, 1020, 1, RULE)
        text(40, y, title, 18, INK, 600)
        text(323, y, "Elapsed" if metric == "replay" else "Sum across consumers", 16, MUTED)
        for j, group in enumerate(samples):
            ms = median(series(group, metric))
            text(830+j*230, y, f"{ms:.3f} ms", 18, (MUTED, POST)[j], 600, "end")
    text(40, 626, "Draws can overlap. Adding their times overstates the wait when both threads are running.", 17, INK)
    text(40, 655, "Shared Rust worker in a test process. The reply precedes approval, writing the file and displaying the result.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
