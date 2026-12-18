"""Collect one fresh headless Rune process per sample."""
import csv
from pathlib import Path
import subprocess
import sys

TEST = "tests::inbox::two_inboxes_keep_focus_scroll_and_paint_independent"
CASES = "right left invalidate clean settled forced".split()
NATIVE = (
    "case,total_ms,view_ms,left_ms,right_ms,left_nodes,right_nodes,views,commits,"
    "paint_ms,instances,animating,sources,idle,timer,live,wakes,"
    "left_rows,right_rows,left_rows_ms,right_rows_ms"
)
MOTION = "step,animating,sources,idle,timer,live,wakes,instances"


def collect(binary, out):
    out.mkdir(parents=True, exist_ok=True)
    with (out / "raw.csv").open("x", newline="") as raw, (
        out / "motion.csv"
    ).open("x", newline="") as motion:
        writers = {}
        for tag, fields, file in [("native", NATIVE, raw), ("motion", MOTION, motion)]:
            writers[tag] = csv.writer(file, lineterminator="\n")
            writers[tag].writerow(["batch", "sample", *fields.split(",")])
        for batch in (1, 2):
            for sample in range(16):
                run = subprocess.run(
                    [binary, "--exact", TEST, "--nocapture"],
                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=20,
                )
                rows = {tag: [] for tag in writers}
                for line in run.stdout.splitlines():
                    tag, _, record = line.partition(" ")
                    if tag in rows:
                        rows[tag].append(record.split(","))
                steps = rows["motion"]
                if (run.returncode or [r[0] for r in rows["native"]] != CASES
                        or not steps or steps[-1][3] != "1"
                        or any(int(r[0]) != i or r[3] != str(int(i == len(steps)))
                               for i, r in enumerate(steps, 1))):
                    raise SystemExit(f"{batch}/{sample}\n{run.stdout}")
                for tag, records in rows.items():
                    writers[tag].writerows([batch, sample, *r] for r in records)


if __name__ == "__main__":
    collect(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
