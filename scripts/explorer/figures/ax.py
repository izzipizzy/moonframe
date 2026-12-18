"""Compare macOS accessibility frames and independent hit probes."""
import json
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/native-validation"
PROBES = (("inside", 20.5), ("81", 81), ("83", 83), ("outside", 121))


def sample(host, source):
    rows = [json.loads(line) for line in (RAW / f"{source}.jsonl").read_text().splitlines()]
    row, = [r for r in rows if r["mode"] == "guard" and r["host"] == host]
    parts = {s["step"]: s for s in row["observed"]}

    def state(mode):
        x, _, width, _ = parts[mode]["buttons"][1]["bounds"]
        results = []
        for key, offset in PROBES:
            probe = parts[f"{mode}-{key}"]
            if "roles" in probe:
                position, hit = probe["x"], probe["belongs"]
            else:
                position, hit = probe["point"][0] - x, probe["hitTarget"]
            if position != offset or hit != (position < width):
                raise ValueError(f"probe disagrees with recorded frame at {offset} in {source}")
            results.append(hit)
        return width, results, parts[mode + "-83"]["roles"][0]

    blocked = state("blocked")
    if blocked != state("ready"):
        raise ValueError(f"enabled and disabled hits differ in {source}")
    return blocked


def chart():
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="548" '
          'viewBox="0 0 1160 548" role="img" aria-labelledby="title desc">')
    print('<title id="title">Where macOS found the button</title>'
          '<desc id="desc">Both candidate patches reduce the accessibility frame from '
          '160 to 82 points. Only the two inner points still hit the button.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1160, 548, "#f9faf8")
    text(38, 40, "MOONFRAME   /   macOS GUEST   /   ACCESSIBILITY", 14, POST, 700)
    text(1120, 40, "16 DEC 2026", 14, MUTED, 700, "end")
    text(36, 85, "Where macOS found the button", 37, INK, 700)
    text(38, 119, "The button occupied 160 points. Only the first 82 were visible. Enabled and disabled tests agreed.", 19)
    x, scale, edge = 216, 2.3, 82
    rect(x + scale*edge, 190, scale*(160-edge), 254, "#f8e9df")
    for pos, label in ((0, "0"), (edge, "Clip at 82"), (160, "160 pt")):
        text(x + pos*scale, 176, label, 16, MUTED, 600, "middle")
    text(766, 148, "Hit at offset (pt)", 14, MUTED, 500, "middle")
    for i, (_, offset) in enumerate(PROBES):
        text(652 + i*76, 176, offset, 16, MUTED, 600, "middle")
    text(960, 176, "Role at 83 pt", 16, MUTED, 600)
    for j, host in enumerate(("gpui", "rune")):
        for i, source in enumerate(("original", host)):
            width, hits, role = sample(host, source)
            y = 225 + j*131 + i*54
            text(38, y+6, ("GPUI", "Rune")[j], 18, INK, 700)
            text(106, y+6, ("Original", "Patched")[i], 16, MUTED)
            rect(x, y-15, width*scale, 30, (INK, POST)[i])
            text(x+13, y+6, f"{width:g} pt", 16, "white", 600)
            for k, hit in enumerate(hits):
                outside = PROBES[k][1] >= edge
                color = "#ad4b21" if outside and hit else POST if hit else MUTED
                text(652 + k*76, y+6, "Hit" if hit else "Miss", 17, color, 600, "middle")
            text(960, y+6, role, 18, INK)
    rect(x + scale*edge-1, 190, 2, 254, "#bf5628")
    text(38, 483, "A hit includes children. At 83 points, Rune exposed text whose parent was the clipped button.", 18, INK)
    text(38, 517, "Source / native-validation  ·  macOS accessibility queries in a guest  ·  VoiceOver navigation remains untested", 15, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
