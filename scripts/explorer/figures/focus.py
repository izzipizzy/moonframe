"""Read each control's AXFocused flag and compare draft lengths around a typed key."""
import json
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/press-focus"
LABELS = {
    "ax-Plain": "Plain button",
    "ax-Explicit": "Explicit handler",
    "ax-OptIn": "Handler requests focus",
    "ax-Keep": "Mouse focus suppressed",
    "ax-Parent": "Parent button",
    "ax-Child": "Nested button",
    "ax-Back": "Blocked center",
    "ax-Disabled": "Disabled button",
    "focus-Plain": "Focus plain button",
    "focus-Disabled": "Focus disabled button",
    "focus-Draft": "Focus draft",
    "pointer-Plain": "Click plain button",
    "pointer-Keep": "Mouse focus suppressed",
    "pointer-Back": "Click covered center",
}


def read(record):
    trials = [event for event in record["events"] if event["step"] == "trial"]
    if record["status"] or [r["id"] for r in trials] != list(LABELS):
        raise ValueError("unexpected guest focus sequence")
    for row in trials:
        focus, = row["after"]["flags"]
        added = row["typed"]["length"] - row["after"]["length"]
        if added not in (0, 1) or row["before"]["length"] != row["after"]["length"]:
            raise ValueError("unexpected draft edit")
        yield focus, bool(added)


def chart():
    rows = [json.loads(line) for line in (RAW / "guest.jsonl").read_text().splitlines()]
    if [row["arm"] for row in rows] != ["custom", "revised"]:
        raise ValueError("missing GPUI comparison arm")
    before, after = [list(read(row)) for row in rows]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1070" height="876" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Where did the next character go?</title>'
          '<desc id="desc">Each trial starts by restoring focus. The table shows '
          'the focused control after an action and whether the draft then grew by one character.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1070, 876, "#f9faf8")
    text(40, 38, "MOONFRAME   /   GPUI   /   MACOS GUEST", 14, POST, 700)
    text(38, 85, "Where did the next character go?", 37, INK, 700)
    text(40, 121, "After each action the guest typed d. The focus columns show the active control just before typing.", 17)
    for x, label in ((380, "Previous fallback"), (721, "Bound handler")):
        text(x, 170, label, 20, INK, 600)
        text(x, 199, "Focus", 15, MUTED)
        text(x+142, 199, "Draft changed?", 15, MUTED)
    y = 199
    for i, (key, label) in enumerate(LABELS.items()):
        if key in {"focus-Plain", "pointer-Plain"}:
            y += 41
        if key in {"ax-Plain", "focus-Plain", "pointer-Plain"}:
            text(40, y, {"ax": "AXPress", "focus": "Explicit AX focus", "pointer": "Mouse click"}[key.split("-")[0]], 17, INK, 600)
        y += 35
        different = before[i] != after[i]
        rect(40, y-24, 990, 1, "#d5e0e1")
        text(40, y, label, 17)
        for j, (focus, accepted) in enumerate((before[i], after[i])):
            x = 380+341*j
            color = POST if different else INK
            if different:
                rect(x-10, y-21, 294, 29, "#daeeea" if j else "#ebedee")
            text(x, y, focus, 17, color if j else INK, 600 if different else 400)
            text(x+142, y, "Yes" if accepted else "No", 17, color if j else INK, 600 if different else 400)
    text(40, 817, "Highlighted rows changed. Each trial started in Draft except Focus draft, which started on Plain.", 17)
    text(40, 846, "One run per patch. Focus comes from each control’s AXFocused flag. VoiceOver was off.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
