"""Follow the same paired launches from AppKit through a background search."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
PAIRS = runpy.run_path(str(HERE / "benchmark_series.py"))["gesture_pairs"]
STAGES = (
    ("up_send_us", "App dispatch"),
    ("up_start_us", "Search starts"),
    ("up_finish_us", "Ranking ready"),
    ("up_commit_us", "Changed frame"),
    ("up_callback_us", "Changed capture"),
    ("up_green_callback_us", "Final color"),
)
RULE = "#d5e0e1"


def chart():
    groups = PAIRS(HERE / "drain-async/trials.csv")
    deltas = {
        (hold, key): [(float(b[key]) - float(a[key])) / 1000 for a, b in pairs]
        for hold, pairs in groups.items() for key, _ in STAGES
    }
    limit = max(5, 5*ceil(max(abs(x) for row in deltas.values() for x in row)/5))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="718" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Did early input help a background search?</title>'
          '<desc id="desc">Each dot is a paired time difference since mouse-up. '
          'The same six pairs per hold are followed through the search and capture.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1120, 718, "#f9faf8")
    text(40, 38, "MOONFRAME / RUNE / MACOS GUEST", 14, POST, 700)
    text(38, 86, "Did the search finish sooner?", 37, INK, 700)
    text(40, 122, "A warm provider ranks 81,920 synthetic issues. Dots show the candidate minus baseline for each matched pair.", 17)
    for j, (_, name) in enumerate(STAGES):
        y = 268 + j*60
        text(40, y+6, name, 18, INK, 500)
    for i, (hold, pairs) in enumerate(groups.items()):
        x = 235 + i*440
        early = sum(int(b["early"]) for _, b in pairs)
        text(x, 180, ("12 ms hold", "55 ms hold")[i], 22, INK, 700)
        text(x+405, 180, f"{early} of {len(pairs)} early", 17, POST, 600, "end")
        text(x, 220, f"−{limit} ms", 15, MUTED)
        text(x+154, 220, "0", 15, MUTED, 500, "middle")
        text(x+308, 220, f"+{limit} ms", 15, MUTED, 400, "end")
        text(x+405, 220, "Median ms", 15, MUTED, 500, "end")
        rect(x+154, 238, 1, 360, MUTED)
        for j, (key, _) in enumerate(STAGES):
            y = 268 + j*60
            rect(x, y, 308, 1, RULE)
            values = deltas[hold, key]
            for k, value in enumerate(values):
                dx = x+154+154*value/limit
                dy = 48*((k+.5)/len(values)-.5)
                color = POST if value < 0 else "#b35a33"
                print(f'<circle cx="{dx:.2f}" cy="{y+dy:.2f}" r="4.8" fill="{color}" stroke="white"/>')
            text(x+405, y+6, f"{median(values):+.2f}", 18, INK, 600, "end")
    rect(40, 622, 1040, 1, RULE)
    text(40, 659, "Left of zero means earlier. Every row starts at mouse-up return, so the times do not add up.", 17)
    text(40, 688, "The last observation is a capture callback. The experiment cannot time physical presentation.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
