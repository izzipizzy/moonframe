"""Show worker occupancy and paired dispatch results without stacking medians."""
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))
from controlled import service_pairs

METRICS = (("up_send", "Mouse-up to dispatch"), ("queue", "Prior request still running"),
           ("handoff", "Handoff once free"), ("service", "Worker service"),
           ("up_finish", "Mouse-up to completion"))


def chart():
    groups = service_pairs(HERE / "drain-control/trials.csv")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="882" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Controlled worker delay under repeated input</title>'
          '<desc id="desc">Six paired launch blocks per service time. Each row shows '
          'the median time for each build, the paired change and its consistency.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 882, "#f9faf8")
    text(40, 38, "MOONFRAME / RUNE / macOS GUEST", 14, POST, 700)
    text(38, 86, "Can the worker use an earlier dispatch?", 37, INK, 700)
    text(40, 124, "Each window receives two bursts of eight clicks. The provider waits for a deadline on each request.", 17)
    for j, (ms, windows) in enumerate(groups.items()):
        y = 180 + j*325
        interval = median(float(r["interval_us"]) for pair in windows for r in pair)/1000
        text(40, y, f"{ms} ms service target", 22, INK, 700)
        text(1060, y, f"{interval:.1f} ms between posts within bursts", 16, MUTED, 400, "end")
        for x, heading in ((449, "Baseline"), (619, "Early press"), (800, "Paired change"), (1060, "Six paired blocks")):
            text(x, y+38, heading, 15, MUTED, 600, "end")
        for i, (metric, label) in enumerate(METRICS):
            yy = y+77+43*i
            rect(40, yy-25, 1020, 1, "#d5e0e1")
            weight = 700 if metric == "up_finish" else 400
            text(40, yy+2, label, 17, INK, weight)
            pairs = [(float(a[metric+"_us"]), float(b[metric+"_us"])) for a, b in windows]
            for k, values in enumerate(zip(*pairs, strict=True)):
                text(449+170*k, yy+2, f"{median(values)/1000:.2f}", 18, INK, weight, "end")
            changes = [(b-a)/1000 for a, b in pairs]
            change = median(changes)
            text(800, yy+2, f"{change:+.2f}", 18, INK, 600, "end")
            for block, delta in enumerate(changes):
                color = POST if delta < 0 else "#b35a33" if delta > 0 else "#bcc9cf"
                rect(898+28*block, yy-13, 22, 16, color)
    rect(40, 783, 1020, 1, "#d5e0e1")
    text(40, 815, "Milliseconds. Each column summarizes window medians. The change pairs windows before taking the median.", 16, MUTED)
    for j, (color, label) in enumerate(((POST, "Shorter"), ("#b35a33", "Longer"), ("#bcc9cf", "Equal"))):
        rect(40+137*j, 841, 17, 14, color)
        text(66+137*j, 854, label, 16)
    text(1060, 854, "Completion is measured directly. Medians do not add.", 16, MUTED, 400, "end")
    print('</g></svg>')


if __name__ == "__main__":
    chart()
