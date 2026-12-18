"""Compare dispatch and worker completion for each matched pair of windows."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
PAIRS = runpy.run_path(str(HERE / "benchmark_series.py"))["gesture_pairs"]
LATE = "#aa502c"
RULE = "#d5e0e1"


def chart():
    pairs = PAIRS(HERE / "drain-stream/trials.csv", stream=True)["stream"]
    windows = [r for pair in pairs for r in pair]

    def total(key):
        return sum(int(r[key]) for r in windows)

    height = 436 + len(pairs)*54
    print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="{height}" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Dispatch and search under repeated input</title>'
          '<desc id="desc">Each row compares one pair of Rune launches. '
          'Negative changes favor the early press candidate. Each panel has its own scale.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, height, "#f9faf8")
    text(40, 38, "MOONFRAME / RUNE / macOS GUEST", 14, POST, 700)
    text(38, 88, "What gets faster when clicks arrive in bursts?", 36, INK, 700)
    text(40, 124, "Each row compares two windows. Time starts at native mouse-up return for each click.", 18)
    text(40, 154, "Change in median time per window, in milliseconds. Negative means earlier. The panels use different scales.", 16, MUTED)
    end = height-166
    text(40, 251, "Block", 15, MUTED, 600)
    for i, (base, _) in enumerate(pairs):
        text(60, 300+i*54, base["block"], 18, INK, 500, "middle")
    rect(40, end-17, 1020, 1, RULE)
    text(40, end+22, "Median", 16, INK, 600)
    for key, x, title in (("up_send_us", 310, "Luau dispatch"), ("up_finish_us", 790, "Worker finished ranking")):
        changes = [(float(b[key])-float(a[key]))/1000 for a, b in pairs]
        step = 10 if max(map(abs, changes)) > 10 else 1
        limit = max(1, ceil(max(map(abs, changes))/step))*step
        text(x-166, 211, title, 22, INK, 600)
        for sign in (-1, 0, 1):
            mid = x+166*sign
            text(mid, 251, f"{sign*limit:+}" if sign else "0", 15, MUTED, 400, "middle")
            rect(mid, 264, 1, end-281, MUTED if not sign else RULE)
        for i, v in enumerate(changes):
            y = 294 + i*54
            width = abs(v)*166/limit
            color = POST if v < 0 else LATE
            rect(x-width if v < 0 else x, y-9, width, 18, color)
            text(x+253, y+6, f"{v:+.2f}", 17, color, 600, "end")
        text(x+253, end+22, f"{median(changes):+.2f} ms", 19, INK, 700, "end")
    rect(40, end+44, 1020, 1, RULE)
    text(40, end+81, f'{total("actions")} actions from {total("posts")} clicks   /   {total("missed")} missed   /   '
         f'{total("duplicates")} duplicates   /   {total("idle_ticks")} idle ticks   /   {total("idle_commits")} idle commits', 18, INK, 600)
    text(40, end+121, "Two bursts per window. The worker handles a queue of searches. Neither clock measures pixel presentation.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
