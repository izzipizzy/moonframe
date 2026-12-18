"""Place shell dispatch, the matching tagged commit and its callback on one clock."""
from math import ceil
from pathlib import Path
import runpy
from statistics import median

from dispatch import INK, MUTED, POST, rect, text

REPORT = Path(__file__).resolve().parents[1] / "input-restart/report.py"
SEND, PIXEL, RULE = "#b44415", "#315c9b", "#cfdcdd"
LABELS = (
    ("gpui-trace-short", "GPUI", "Trace"),
    ("rune-trace-short", "Rune", "Trace"),
    ("rune-gate-short", "Rune", "Conditional restart"),
    ("rune-skip-short", "Rune", "Skip one tick"),
    ("rune-trace-long", "Rune", "Trace"),
    ("rune-gate-long", "Rune", "Conditional restart"),
)


def chart():
    report = runpy.run_path(str(REPORT))
    records = {(meta["condition"], meta["block"]): (m, d) for meta, m, d in report["trials"]()
               if meta["block"] >= 0}
    keys = ("up_return_to_dispatch", "up_return_to_commit", "up_return_to_callback")
    limit = max(m[keys[-1]] for m, _ in records.values()) / 1000
    step = max(5, 5 * ceil(limit / 25))
    scale = 490 / (5 * step)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1180" height="878" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Did faster dispatch reach the screen capture sooner?</title>'
          '<desc id="desc">Six matched blocks of six conditions, timed from the return of mouse-up. '
          'Hollow orange circles mark conditional launches that did not decline a restart.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1180, 878, "#f9faf8")
    text(38, 38, "MOONFRAME   /   DISPLAY LINK RESTART   /   MACOS GUEST", 14, POST, 700)
    text(36, 84, "Did faster dispatch reach the screen capture sooner?", 36, INK, 700)
    text(38, 120, "Each line is a fresh launch. Zero marks return from mouse-up. GPUI can dispatch inside the call.", 18)
    for x, color, name in ((38, SEND, "Shell dispatch"), (233, POST, "Tagged Metal commit"), (494, PIXEL, "First changed callback")):
        rect(x, 148, 13, 13, color)
        text(x+21, 161, name, 16)
    text(38, 205, "Host  /  condition", 15, MUTED, 600)
    text(282, 205, "Hold", 15, MUTED, 600, "end")
    for i in range(6):
        x = 332 + i*98
        rect(x, 218, 1, 572, MUTED if not i else RULE)
        text(x, 205, f"{i*step} ms", 14, MUTED, 500, "middle")
    for x, label, color in ((932, "Dispatch", SEND), (1034, "Commit", POST), (1142, "Callback", PIXEL)):
        text(x, 205, label, 15, color, 600, "end")
    for i, (name, host, caption) in enumerate(LABELS):
        y = 230 + 96*i
        dwell = report["driver"]["HOLDS"][name.split("-")[-1]] / 1000
        text(38, y+24, host, 18, INK, 600)
        text(38, y+49, caption, 16, MUTED)
        text(282, y+37, f"{dwell:g} ms", 16, MUTED, 500, "end")
        trials = [records[name, b] for b in range(6)]
        for j, (m, d) in enumerate(trials):
            line = y+13*j
            xs = [332 + scale * m[k]/1000 for k in keys]
            rect(xs[0], line-1, xs[-1]-xs[0], 2, "#abc2ce")
            # The send and commit can be less than one pixel apart.
            rect(round(xs[1], 2)-1, line-5, 2, 10, POST)
            fill = "#fff" if "-gate-" in name and "declined" not in d else SEND
            print(f'<circle cx="{xs[0]:.2f}" cy="{line}" r="3" fill="{fill}" stroke="{SEND}"/>')
            print(f'<circle cx="{xs[2]:.2f}" cy="{line}" r="4" fill="{PIXEL}"/>')
        for k, x, color in zip(keys, (932, 1034, 1142), (SEND, POST, PIXEL), strict=True):
            value = median(m[k] for m, _ in trials)/1000
            text(x, y+39, f"{value:.2f}", 19, color, 600, "end")
        rect(38, y+81, 1104, 1, RULE)
    text(38, 825, "Right columns show medians in ms. Holds are requested mouse-down durations. Lines run from block 0 to 5.", 16, MUTED)
    text(38, 853, "Hollow markers mean the conditional probe did not intervene. Capture callbacks do not measure physical display.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
