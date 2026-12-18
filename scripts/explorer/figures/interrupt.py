"""Show deltas so the seeded counter and the guest's cumulative count are comparable."""
from collections import defaultdict
from csv import DictReader
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

SOURCE = Path(__file__).resolve().parents[1] / "raw/button-interrupt/samples.csv"


def actions():
    traces = defaultdict(dict)
    with SOURCE.open() as file:
        for row in DictReader(file):
            key = tuple(row[k] for k in ("host", "input", "case", "arm"))
            step = row["step"]
            if step in traces[key]:
                raise ValueError(f"duplicate {key} at {step}")
            traces[key][step] = int(row["count"])
    result = {}
    for key, trace in traces.items():
        counts = [trace[step] for step in ("ready", "up", "fresh", "repeat")]
        result[key] = [b-a for a, b in zip(counts, counts[1:])]
    return result


def chart():
    data = actions()
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="758" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">A button disabled during a held press</title>'
          '<desc id="desc">Each cell shows changes to a Luau counter on release and two '
          'subsequent presses. Orange flags an unexpected activation or a missed press.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 758, "#f9faf8")
    text(40, 38, "MOONFRAME / GPUI / LUAU BUTTON", 14, POST, 700)
    text(38, 88, "Should the original press still count?", 37, INK, 700)
    text(40, 128, "Hold the mouse or Space through two redraws. Release while enabled. Then press twice more.", 18)
    text(40, 164, "The same button stays mounted. Each number counts Luau actions for that step.", 16, MUTED)
    for col, name in enumerate(("GPUI 0.3.0", "With cancellation")):
        x = 495 + 318*col
        text(x+100, 214, name, 21, INK, 600, "middle")
        for i, label in enumerate(("Release", "Fresh", "Repeat")):
            text(x+100*i, 250, label, 15, MUTED, 600, "middle")
    for x, heading in ((40, "Environment"), (179, "Input"), (285, "While held")):
        text(x, 250, heading, 15, MUTED, 600)
    for i, (host, location) in enumerate((("headless", "Headless"), ("guest", "macOS VM"))):
        for j, (device, label) in enumerate((("pointer", "Mouse"), ("keyboard", "Space"))):
            top = 267 + i*202 + j*96
            rect(40, top, 1020, 1, "#d5e0e1")
            if not j:
                text(40, top+31, location, 17, INK, 600)
            text(179, top+31, label, 17)
            for k, (case, status) in enumerate((("redraw", "Kept enabled"), ("interrupt", "Disabled briefly"))):
                y = top+25+45*k
                text(285, y+6, status, 17)
                expected = (1-k, 1, 1)
                for col, arm in enumerate(("stock", "patched")):
                    values = data.pop((host, device, case, arm))
                    for n, value in enumerate(values):
                        x = 495 + 318*col + n*100
                        ok = value == expected[n]
                        rect(x-47, y-18, 94, 36, "#e2f1ed" if ok else "#fbe5d7")
                        text(x, y+6, value, 18, POST if ok else "#a14620", 700, "middle")
    if data:
        raise ValueError(f"unplotted traces {list(data)}")
    text(40, 715, "Expected in teal. A disabled frame should cancel the held press. Both fresh presses should still work.", 17, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
