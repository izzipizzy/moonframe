"""Draw guest AXPress requests alongside the callbacks received by the GPUI application."""
import runpy
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

REPLAY = Path(__file__).resolve().parents[1] / "overlap-press/replay.py"
CASES = {
    "ax-Back": ("Blocked center", "Back", []),
    "ax-Front": ("Blocking layer", "Front", ["Front"]),
    "ax-Custom": ("Explicit handler", "Custom", ["Explicit"]),
    "ax-Shared": ("Shared hit area", "Shared", ["Shared"]),
    "ax-Parent": ("Contains another button", "Parent", ["Parent"]),
    "ax-Child": ("Inside another button", "Child", ["Child"]),
    "ax-Glass": ("Shared upper layer", "Glass", ["Glass"]),
    "ax-Shield": ("Over explicit handler", "Shield", ["Shield"]),
    "pointer-Front": ("Pointer at center", "Front", ["Front"]),
    "pointer-Back": ("Pointer at exposed edge", "Back", ["Back"]),
}


def chart():
    runs = runpy.run_path(str(REPLAY))["summary"]()
    if any(set(run["receipts"]) != CASES.keys() for run in runs.values()):
        raise ValueError("unexpected guest sequence")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1070" height="712" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Which button heard the press?</title>'
          '<desc id="desc">The same GPUI app with two different accessibility patches. '
          'Callbacks are grouped by request, including two real pointer controls.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1070, 712, "#f9faf8")
    text(40, 38, "MOONFRAME   /   GPUI   /   MACOS GUEST", 14, POST, 700)
    text(38, 86, "Which button heard the press?", 38, INK, 700)
    text(40, 122, "One application run per patch. Each cell lists every callback observed after the request.", 18)
    for x, label in ((40, "AXPress scenario"), (321, "Target"), (505, "Previous patch"), (786, "Bound handler")):
        text(x, 176, label, 17, MUTED, 600)
    for i, (step, (case, target, expected)) in enumerate(CASES.items()):
        y = 214 + i*39 + (48 if i >= 8 else 0)
        if i == 8:
            text(40, y-41, "Pointer controls", 17, MUTED, 600)
        text(40, y, case, 17)
        text(321, y, target, 18, INK, 600)
        for j, arm in enumerate(("custom", "revised")):
            receipts = runs[arm]["receipts"][step]
            x = 490+j*281
            ok = receipts == expected
            rect(x, y-24, 261, 34, "#daeeea" if ok else "#f7e4dc")
            text(x+15, y, " + ".join(receipts) or "No callback", 18, POST if ok else "#9a401f", 600)
    text(40, 656, "The overlap blocks a pointer at the center of Back. Suppressing that fallback prevents a click on Front.", 17)
    text(40, 684, "Direct accessibility requests in a virtual Mac. VoiceOver navigation and physical hardware require separate tests.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
