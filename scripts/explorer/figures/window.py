"""Show each block's change in latency from mouse-up to three different boundaries."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

HERE = Path(__file__).resolve().parents[1]
PAIRS = runpy.run_path(str(HERE / "benchmark_series.py"))["gesture_pairs"]
METRICS = {"up_send_us": "App dispatch", "up_commit_us": "Tagged commit",
           "up_callback_us": "Changed capture"}
RULE = "#d5e0e1"


def chart():
    groups = PAIRS(HERE / "drain-window/trials.csv")
    deltas = {
        (hold, key): [(float(b[key]) - float(a[key])) / 1000 for a, b in pairs]
        for hold, pairs in groups.items() for key in METRICS
    }
    limit = max(5, 5 * ceil(max(abs(x) for row in deltas.values() for x in row) / 5))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1090" height="714" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">When did a Rune click reach the app and screen capture?</title>'
          '<desc id="desc">Each dot compares one candidate launch with its baseline in '
          'the same block. Negative values mean the candidate reached that stage sooner.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1090, 714, "#f9faf8")
    text(40, 38, "MOONFRAME / RUNE / MACOS GUEST", 14, POST, 700)
    text(38, 86, "When did the click reach each stage?", 37, INK, 700)
    text(40, 122, "Time from AppKit mouse-up return, candidate minus baseline. Each dot is one matched pair of launches.", 17)
    text(40, 170, "Requested hold", 16, MUTED, 600)
    text(258, 170, f"← {limit} ms earlier", 16, POST, 600)
    text(570, 170, "No change", 16, MUTED, 500, "middle")
    text(882, 170, f"{limit} ms later →", 16, MUTED, 600, "end")
    text(1050, 170, "Median", 16, MUTED, 600, "end")
    for i, (hold, pairs) in enumerate(groups.items()):
        top = 207 + i * 217
        waits = sum(int(b["wait"]) for _, b in pairs)
        early = sum(int(b["early"]) for _, b in pairs)
        text(40, top, {"short": "12 ms", "long": "55 ms"}[hold], 21, INK, 700)
        text(258, top, f"Candidate waited on restart in {waits} of {len(pairs)} launches. It delivered {early} presses early.", 16, MUTED)
        rect(570, top+13, 1, 161, INK)
        for j, (key, label) in enumerate(METRICS.items()):
            y = top + 40 + j*54
            text(40, y+6, label, 18, INK, 500)
            rect(258, y, 624, 1, RULE)
            values = deltas[hold, key]
            for k, value in enumerate(values):
                x = 570 + 312*value/limit
                dy = 38*((k+.5)/len(values)-.5)
                color = POST if value < 0 else "#b35a33"
                print(f'<circle cx="{x:.2f}" cy="{y+dy:.2f}" r="5" fill="{color}" stroke="white"/>')
            text(1050, y+6, f"{median(values):+.2f} ms", 19, INK, 600, "end")
    rect(40, 621, 1010, 1, RULE)
    text(40, 655, "All measured blocks count, including launches where the early path stayed closed. Pilots are separate.", 17)
    text(40, 685, "The last row ends at the first changed capture callback. Physical display latency remains unmeasured.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
