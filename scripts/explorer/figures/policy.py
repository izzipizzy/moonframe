"""Distinguish focus movement from action delivery in the three guest sequences."""
from csv import DictReader
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

SOURCE = Path(__file__).resolve().parents[1] / "raw/focus-policy/summary.csv"
ARMS = ("semantic", "guarded", "native")
RULE = "#cedbdd"
STEPS = (
    ("focus", "Disable the focused button", "disable"),
    ("focus", "Tab from Before", "skip-forward"),
    ("focus", "Shift-Tab from After", "skip-reverse"),
    ("focus", "Request focus from Before", "disabled-focus"),
    ("callbacks", "Accessibility press", "disabled-press"),
    ("callbacks", "Space while disabled", "disabled-space"),
    ("callbacks", "Return while disabled", "disabled-return"),
    ("callbacks", "Space after focus request", "refocused-space"),
    ("callbacks", "Pointer click", "disabled-pointer"),
    ("callbacks", "Press after enabling again", "recovered-press"),
)


def interrupted(file, device):
    section = (SOURCE.parent / file).read_text().split(f"test kit_{device}_interrupted ... ")[1]
    observations = [line.split("clicks=")[1] for line in section.split("\ntest ")[0].splitlines()
                    if line.startswith("disabled=")]
    if observations[:4] != ["[]"]*4:
        raise ValueError("unexpected action before release")
    if observations[4:] == ['["Target"]']:
        return "Fired"
    if observations[4:] == ["[]", '["Target"]']:
        return "Cancelled"
    raise ValueError("missing release or recovery")


def chart():
    with SOURCE.open() as source:
        records = list(DictReader(source))
    data = {(row["arm"], row["step"]): row for row in records}
    if len(data) != len(records):
        raise ValueError("repeated focus step")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1090" height="982" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Can a disabled button still act?</title>'
          '<desc id="desc">Two custom GPUI controls and a native AppKit control. '
          'Focus and button callback delivery are shown separately.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1090, 982, "#f9faf8")
    text(40, 38, "MOONFRAME / GPUI AND APPKIT / MACOS GUEST", 14, POST, 700)
    text(38, 86, "Can a disabled button still act?", 37, INK, 700)
    text(40, 122, "Each trial has a button named Target, with controls named Before and After on either side.", 17)
    for i, title in enumerate(("GPUI flag only", "GPUI guarded", "AppKit button")):
        text(480+225*i, 178, title, 18, INK, 600, "middle")
    text(40, 178, "Where focus ended", 18, INK, 700)
    for j, (metric, label, step) in enumerate(STEPS):
        y = 218 + j*39
        if metric == "callbacks":
            y += 48
            if j == 4:
                text(40, y-41, "Did Target fire?", 18, INK, 700)
        rect(40, y-25, 1010, 1, RULE)
        text(40, y, label, 17)
        for i, arm in enumerate(ARMS):
            row = data[arm, step]
            if int(row["enabled"]) != int(step == "recovered-press"):
                raise ValueError(f"unexpected state at {arm} {step}")
            x = 480+225*i
            label_value = row[metric]
            fired = metric == "callbacks" and "Target" in label_value.split("+")
            if metric == "callbacks":
                label_value = "Yes" if fired else "No"
            if fired and row["enabled"] == "0":
                rect(x-107, y-23, 214, 34, "#fbe1ce")
            if metric == "focus" and label_value == "Target":
                rect(x-107, y-23, 214, 34, "#dceeea")
            text(x, y, label_value, 17, INK, 500, "middle")
    text(40, 665, "The guarded control skips disabled tab stops and removes activation handlers. An explicit focus request still works.", 16)
    text(40, 697, "One sequence per build. Native Tab also skipped the enabled button with these guest settings. VoiceOver was off.", 16, MUTED)
    rect(40, 726, 1010, 1, RULE)
    text(40, 770, "What if the button is enabled again before release?", 23, INK, 700)
    text(40, 803, "Separate headless test on gpui-base. Hold down, disable, re-enable, then release without moving focus.", 16, MUTED)
    for i, (name, file) in enumerate((("Stock GPUI", "kit.log"), ("Bound handler", "kit-control.log"),
                                      ("Bound + cancellation", "kit-fixed.log"))):
        x = 480+225*i
        text(x, 850, name, 17, INK, 600, "middle")
        for j, (label, device) in enumerate((("Release Space", "key"), ("Release mouse", "mouse"))):
            y = 890+39*j
            if not i:
                text(40, y, label, 17)
            value = interrupted(file, device)
            rect(x-107, y-23, 214, 34, "#fbe1ce" if value == "Fired" else "#dceeea")
            text(x, y, value, 17, INK, 500, "middle")
    print('</g></svg>')


if __name__ == "__main__":
    chart()
