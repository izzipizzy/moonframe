"""Same-buffer motion traces. Every point represents a captured sample."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "sibling-motion/report.py"


def chart():
    study = runpy.run_path(str(REPORT))
    trials = study["paired"]()
    records = {r["pid"]: r for r in study["records"]("paired")}
    origins = {pid: min(t["first_callback"] for t in trials if t["pid"] == pid) for pid in records}
    last = max(t["exact_callback"] - origins[t["pid"]] for t in trials)
    step = max(50, ceil(last/200000) * 50)
    scale = 348 / (4000 * step)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="802" '
          'viewBox="0 0 1160 802" role="img" aria-labelledby="title desc">')
    print('<title id="title">One click, three neighboring rows</title>'
          '<desc id="desc">Each line plots sampled green intensity from the first changed '
          'buffer to sustained exact green. Dots share a clock across siblings.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 802, "#f9faf8")
    text(36, 39, "MOONFRAME   /   LUAU   /   SIBLING MOTION", 14, POST, 700)
    text(1124, 39, "16 DEC 2026", 14, MUTED, 700, "end")
    text(34, 85, "One click, three neighboring rows", 39, INK, 700)
    text(36, 123, "Each line follows one row from the first change anywhere in its group. Each dot is a sampled fill.", 18)
    text(36, 182, "Luau style", 16, INK, 600)
    for col, host in enumerate(("gpui", "rune")):
        x = 215 + col * 464
        text(x, 165, "GPUI" if not col else "Rune", 21, INK, 700)
        text(x+439, 165, "Median to exact", 14, MUTED, 600, "end")
        for n in range(5):
            at = x + n * 87
            text(at, 199, f"{step*n} ms", 13, MUTED, anchor="middle")
            rect(at, 213, 1, 474, "#d5dede")
        for i, style in enumerate(("instant", "default", "fade")):
            y = 228 + i*162
            if not col:
                label = ("none", "Default", "fade 300ms")[i]
                text(36, y+58, label, 18, INK, 600)
                rect(36, y+136, 1088, 1, "#c6d1d2")
            observations = [t for t in trials if t["host"] == host and t["style"] == style]
            elapsed = []
            for row in observations:
                pid = row["pid"]
                trial = records[pid]
                line = y + row["block"] * 22
                duration = row["exact_callback"] - origins[pid]
                elapsed.append(duration / 1000)
                if not col:
                    text(182, line+4, row["block"], 13, MUTED, anchor="end")
                rect(x, line-.6, duration*scale, 1.2, MUTED)
                for frame, stamp in zip(trial["rows"], trial["samples"], strict=True):
                    offset = stamp[7] - trial["post"] - origins[pid]
                    if offset < 0 or offset > duration:
                        continue
                    start = (row["position"]-1)*9
                    red, green, blue = frame[start+1:start+7:2]
                    fill = f"#{red:02x}{green:02x}{blue:02x}"
                    radius = 5 if offset == duration else 3.6
                    print(f'<circle cx="{x+scale*offset:.2f}" cy="{line}" r="{radius}" '
                          f'fill="{fill}" stroke="#203b48" stroke-width=".7"/>')
            text(x+439, y+61, f"{median(elapsed):.1f} ms", 16, POST, 600, "end")
    text(36, 729, "The larger dot ends each trace. The same block number follows one click across all three styles on that host.", 16)
    text(36, 764, "Source  /  sibling-motion  ·  Guest callback times, six launches per renderer. Row order varies on each launch.", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
