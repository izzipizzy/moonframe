"""Compare the two clocks with the exact target for each detached drawable."""
import csv
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

ROOT = Path(__file__).resolve().parents[1] / "raw/reader-hardware"


def chart():
    with (ROOT / "targets.csv").open() as source:
        rows = [r for r in csv.DictReader(source) if not r["run"].startswith("pilot")]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="940" height="740" '
          'role="img" aria-labelledby="title desc"><title id="title">Submission and GPU time</title>'
          '<desc id="desc">Each row shows the two reported times relative to one detached '
          'drawable’s deadline. Negative values are early.</desc><g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 940, 740, "#f9faf8")
    text(38, 44, "MOONFRAME / METAL / MAC CONTROL", 16, POST, 700)
    text(37, 94, "What happened before the deadline?", 38, INK, 700)
    text(38, 134, "12 detached drawables across four launches. Each row uses its own target as zero.", 20)
    text(38, 183, "Run  /  ID", 18, MUTED, 600)
    for tick in range(-20, 101, 20):
        x = 253 + tick*4
        rect(x, 200, 2 if not tick else 1, 424, INK if not tick else "#d0dadb")
        text(x, 183, f"{tick:+d}" if tick else "0", 16, MUTED, 500, "middle")
    orange = "#b34622"
    text(792, 183, "Commit", 18, POST, 700, "end")
    text(904, 183, "GPU end", 18, orange, 700, "end")
    for i, row in enumerate(rows):
        y = 222 + i*35
        if i % 3 == 0:
            rect(38, y-22, 865, 1, "#d0dadb")
        text(38, y+6, f"{row['run'].split('-')[0].title()}  /  {row['drawable']}", 17)
        commit, gpu = (-float(row[key + "_slack_us"])/1000 for key in ("commit", "gpu"))
        rect(253 + 4*commit, y-1, 4*(gpu-commit), 2, MUTED)
        for value, color, end in ((commit, POST, 792), (gpu, orange, 904)):
            x = 253 + 4*value
            print(f'<circle cx="{x:.3f}" cy="{y}" r="5" fill="{color}"/>')
            text(end, y+6, f"{value:+.2f}", 18, color, 600, "end")
    rect(38, 625, 865, 1, "#d0dadb")
    text(38, 664, "Milliseconds relative to the deadline. Negative values are early.", 19, INK, 600)
    text(38, 695, "The layer had no window. All presentation timestamps were zero.", 18, MUTED)
    text(38, 721, "Other builds were active. These controls test the probe and cannot measure visible frames.", 17, MUTED)
    print("</g></svg>")


if __name__ == "__main__":
    chart()
