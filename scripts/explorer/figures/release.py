"""Draw every release preview, separating window capture from the full wait."""
from csv import DictReader
from pathlib import Path
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/capture-release"
RULE, OVER = "#d3dede", "#b44415"
BUDGET = 8.33


def series():
    with (RAW / "samples.csv").open() as file:
        rows = list(DictReader(file))
    groups = []
    for host in ("gpui", "rune"):
        for arm in ("baseline", "optimized"):
            sample = [r for r in rows if (r["renderer"], r["arm"]) == (host, arm)]
            if not sample or any((r["layout"], r["rows"], r["consumers"]) != ("dense", "96", "4")
                                 for r in sample):
                raise ValueError(f"unexpected fixture for {host} {arm}")
            groups.append(("GPUI" if host == "gpui" else "Rune", arm, sample))
    return groups


def panel(groups, y, key, title, note):
    data = [[float(r[key + "_us"])/1000 for r in rows] for _, _, rows in groups]
    limit = max(max(map(max, data)), BUDGET if key == "capture" else 0)
    step = next(v for v in (0.5, 1, 2, 2.5, 5, 10, 12, 15, 20, 25, 50, 100, 200, 500) if v * 5 >= limit)
    scale = 690 / (5 * step)
    text(40, y, title, 22, INK, 700)
    text(1080, y, note, 16, MUTED, anchor="end")
    text(1080, y+40, "Median", 15, MUTED, 600, "end")
    for tick in range(6):
        x = 252 + tick * 138
        rect(x, y+51, 1, 175, RULE)
        if key != "capture" or abs(tick*step - BUDGET)*scale > 55:
            text(x, y+40, f"{tick*step:g} ms", 15, MUTED, anchor="middle")
    if key == "capture":
        x = 252 + BUDGET * scale
        rect(x, y+51, 2, 175, OVER)
        text(x, y+40, "8.33 ms", 15, OVER, 600, "middle")
    for i, ((host, arm, _), values) in enumerate(zip(groups, data, strict=True)):
        line = y+71+i*45
        color = POST if arm == "optimized" else MUTED
        text(40, line+6, host, 18, INK, 600)
        text(120, line+6, "New check" if arm == "optimized" else "Original", 17, color)
        rect(252, line, 690, 1, RULE)
        for j, value in enumerate(values):
            dy = 26*((j+.5)/len(values)-.5)
            print(f'<circle cx="{252+scale*value:.2f}" cy="{line+dy:.2f}" r="5" fill="{color}" stroke="white"/>')
        text(1080, line+6, f"{median(values):.2f} ms", 19, color, 600, "end")


def chart():
    groups = series()
    samples = [r for _, arm, rows in groups if arm == "optimized" for r in rows]
    shares = [median(100 * float(r["replay_us"]) / float(r["reply_us"]) for r in rows)
              for _, arm, rows in groups if arm == "optimized"]
    over = sum(float(r["capture_us"]) > 8330 for r in samples)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="746" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">How long does a live review take?</title>'
          '<desc id="desc">The top panel shows work on the window thread and the lower panel '
          'shows the entire time to a preview reply. Each dot represents a preview.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1120, 746, "#f9faf8")
    text(40, 38, "MOONFRAME   /   LIVE REVIEW   /   RELEASE TEST WINDOWS", 14, POST, 700)
    text(38, 84, "How long does a live review take?", 38, INK, 700)
    text(40, 120, "Four consumers, each with 96 rows. One dot per preview. Each host used one executable for both checks.", 17)
    panel(groups, 171, "capture", "Window capture",
          f"{over} of {len(samples)} new captures exceeded 8.33 ms")
    panel(groups, 450, "reply", "Command to ready reply", f"Worker share with new check   ·   GPUI {shares[0]:.1f}%   /   Rune {shares[1]:.1f}%")
    text(40, 718, "Scales differ. Worker share is the median of per-preview ratios. Timings exclude display, approval, writes and reload.", 17, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
