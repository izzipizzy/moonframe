"""Compare the same accessibility cases across the four GPUI implementations."""
from pathlib import Path
import re

from dispatch import INK, MUTED, POST, rect, text

ROOT = Path(__file__).resolve().parents[1]
ARMS = {"stock": "Stock", "visible": "Button guard", "listener": "Listener guard", "revised": "Revised"}
FAIL = "#9a401f"
LABELS = {
    "button_fallback": "Button with pointer fallback",
    "button_listener": "Button with explicit listener",
    "disabled_button": "Disabled button",
    "link_fallback": "Link with pointer fallback",
    "link_listener": "Link with explicit listener",
    "disabled_link": "Disabled link",
    "hidden_link_retains_focus_action": "Focus action on a hidden link",
    "moved_to_neighbor": "Target moved near another control",
    "stale_id_at_reused_position": "New identity at the same position",
    "missing_bounds": "Listener left behind after removal",
    "stale_listener_without_advertised_click": "Click withdrawn with listener attached",
    "withdrawn_click_does_not_fall_through": "Click withdrawn with pointer fallback",
    "custom_hook_reads_layout_and_overrides": "Custom bounds read and override",
    "custom_fallback_respects_clip": "Clipped custom pointer fallback",
    "custom_hook_visibility": "Visibility set by a custom hook",
    "late_parent_changes": "Late change to parent geometry or state",
    "late_ancestor_revokes_descendants": "Late change invalidates child targets",
    "synthetic_visibility": "Synthetic child visibility",
    "synthetic_no_pointer_or_stale_dispatch": "Synthetic child without a live listener",
    "translated_and_skewed_leaf": "Translated and skewed child bounds",
}


def read(arm):
    log = (ROOT / "raw/custom-press" / (arm + ".log")).read_text()
    cases = re.findall(r"^test (\w+) \.\.\. (ok|FAILED)$", log, re.M)
    if len(cases) != len(LABELS) or set(dict(cases)) != LABELS.keys():
        raise ValueError("check coverage for " + arm)
    return {name: value == "ok" for name, value in cases}


def chart():
    arms = [read(arm) for arm in ARMS]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1090" height="866" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Which controls can receive an accessible press?</title>'
          '<desc id="desc">Each column runs the same tests. Only the revised candidate '
          'passed all custom bounds and synthetic child checks.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1090, 866, "#f9faf8")
    text(36, 37, "MOONFRAME   /   GPUI 0.3.0   /   HEADLESS ACCESSIBILITY TESTS", 14, POST, 700)
    text(34, 83, "Which controls can receive an accessible press?", 36, INK, 700)
    text(36, 118, "A pass means the action reached the intended target or was correctly suppressed.", 18)
    for i, label in enumerate(ARMS.values()):
        x = 495 + 158*i
        text(x, 159, label, 16, MUTED, 600, "middle")
        text(x, 190, f"{sum(arms[i].values())} / {len(LABELS)}", 22, INK, 700, "middle")
    new = set(re.findall(r"#\[gpui::test\]\nfn (\w+)", (ROOT / "custom-press/custom.rs").read_text()))
    if not new or not new.issubset(LABELS):
        raise ValueError("custom cases missing")
    text(36, 190, "Original listener cases", 18, INK, 600)
    y = 221
    order = sorted(LABELS, key=lambda key: key in new)
    for index, case in enumerate(order):
        if index == len(order) - len(new):
            text(36, y+10, "Custom and synthetic controls", 18, INK, 600)
            y += 42
        title = LABELS[case]
        text(36, y, title, 16)
        for i, arm in enumerate(arms):
            ok = arm[case]
            x = 495 + 158*i
            rect(x-77, y-17, 154, 23, "#daeeea" if ok else "#f7e4dc")
            text(x, y, "Pass" if ok else "Fail", 15, POST if ok else FAIL, 600, "middle")
        y += 27
    text(36, 837, "Each column represents one run. This matrix describes regression coverage and says nothing about failure rates in use.", 16, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
