"""Draw the two renderer-specific headless checks from the raw test logs."""
from pathlib import Path
import runpy

from dispatch import INK, MUTED, POST, rect, text

KIT = Path(__file__).resolve().parents[1]
RAW = KIT / "raw/native-geometry"
RUST = "#ac481a"


def chart():
    replay = runpy.run_path(str(KIT / "native-geometry/replay.py"))
    gpui = replay["gpui"](RAW / "gpui-run1.log")
    rune = replay["rune"](RAW / "rune-run3.log")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="728" '
          'viewBox="0 0 1160 728" role="img" aria-labelledby="title desc">')
    print('<title id="title">Which button receives the action?</title>'
          '<desc id="desc">GPUI used a hidden center for accessibility clicks. '
          'Rune needed both scroll clipping and local transforms to match its pointer grid.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 728, "#f9faf8")
    text(38, 39, "MOONFRAME   /   HEADLESS   /   ACCESSIBILITY", 14, POST, 700)
    text(1120, 39, "16 DEC 2026", 14, MUTED, 700, "end")
    text(36, 86, "Which button receives the action?", 37, INK, 700)
    text(38, 122, "GPUI   /   Only the first 48 points of a 160-point button were visible. The next button began at 48.", 18)
    for x, value in [(38, "Candidate"), (719, "AX width"), (842, "Activation"), (1000, "Hidden row")]:
        text(x, 169, value, 15, MUTED, 600)
    for x, value in [(260, "0 pt"), (404, "48"), (644, "128")]:
        text(x, 169, value, 15, MUTED, 600, "middle")
    labels = {"T": "Target", "N": "Neighbor", "-": "No action"}
    for i, (key, name, width, point) in enumerate([
        ("original", "Original", 160, 80), ("prior", "Clip reported frame", 48, 80),
        ("refined", "Clip frame and click", 48, 24),
    ]):
        y = 187 + i*53
        actions = gpui[key]["activation"]
        text(38, y+22, name, 18, INK, 600)
        rect(260, y, 144, 34, "#d6eeed")
        rect(404, y, 240, 34, "#fae6d7")
        text(332, y+22, "Target", 16, POST, 600, "middle")
        text(524, y+22, "Neighbor", 16, RUST, 600, "middle")
        x = 260 + point*3
        print(f'<path d="M{x-6} {y+42}h12l-6 -8z" fill="{INK}"/>')
        text(719, y+22, f"{width} pt", 17)
        for left, action in [(842, actions[0]), (1000, actions[4])]:
            text(left, y+22, labels[action], 17, RUST if action == "N" else POST, 600)
    text(38, 372, "Triangles mark the inferred center used for a click. The last column tests a separate row after scrolling.", 16, MUTED)
    rect(38, 399, 1084, 1, "#c1cdce")
    text(38, 441, "Rune   /   Where the accessibility tree disagreed with pointer geometry", 23, INK, 700)
    text(38, 472, "Each column uses 1,000 sampled positions across four scroll states, including a return to the start.", 17, MUTED)
    cases = ("Plain", "Zoom", "Turn", "Group", "Skipped")
    columns = ("Plain", "Scaled", "Rotated", "Grouped", "Skipped parent", "Total")
    for i, heading in enumerate(columns):
        text(341 + i*147, 511, heading, 15, MUTED, 600, "middle")
    for i, (key, name) in enumerate([
        ("original", "Original"), ("prior", "Button clip"), ("refined", "Viewport clip"),
        ("affine", "Clip + transforms"),
    ]):
        y = 523 + i*35
        values = [rune[key][case]["mismatch"] for case in cases]
        text(38, y+21, name, 17, INK, 600)
        for j, value in enumerate(values + [sum(values)]):
            x = 341 + j*147
            rect(x-72, y, 144, 32, "#d6eeed" if not value else "#fae6d7")
            text(x, y+21, f"{value:,}", 17, POST if not value else RUST, 700, "middle")
    text(38, 700, "Source  /  native-geometry  ·  Separate fixtures and patch candidates. These probes do not exercise VoiceOver.", 16, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
