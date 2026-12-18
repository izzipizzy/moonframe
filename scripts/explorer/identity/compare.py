"""Compare CPU draws in lockstep within each identity policy."""
import csv
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "rune-bounds"))
import paint


def frames(log):
    with log.open() as lines:
        for line in lines:
            if line.startswith("scene "):
                yield line.strip().split(" ", 1)[1].split(",")


def compare(logs, out):
    out.mkdir(parents=True, exist_ok=True)
    with (out / "frames.csv").open("x") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(["identity", "frame", "instances", "labels", "eager", "stock", "narrow"])
        for policy in ("slot", "key"):
            streams = [frames(logs / f"{mode}-{policy}.txt") for mode in ("eager", "stock", "narrow")]
            seen = {}
            for i, (a, b, c) in enumerate(zip(*streams, strict=True), 1):
                if a[:3] != b[:3] or a[:3] != c[:3] or int(a[0]) != i:
                    raise ValueError((i, a, b, c))
                writer.writerow([policy, *a, b[3], c[3]])
                seen[i] = int(a[1])
            if not seen:
                raise ValueError("no observed frames")
            for mode in ("eager", "stock"):
                left, right = (paint.draws(logs / f"{v}-{policy}.txt") for v in (mode, "narrow"))
                counts = {}
                observed = {}
                for (frame, i, a), (other, j, b) in zip(left, right, strict=True):
                    if (frame, i) != (other, j):
                        raise ValueError((frame, i, other, j))
                    if i != observed.get(frame, 0):
                        raise ValueError("draw index discontinuity")
                    observed[frame] = i + 1
                    for field, x, y in zip(paint.FIELDS, a, b, strict=True):
                        if x != y:
                            size = tuple(map(float, a[0].split(",")[2:]))
                            if field != "fill" or size != ((32, 32) if mode == "eager" else (400, 64)):
                                raise ValueError((frame, i, field))
                            counts[frame] = counts.get(frame, 0) + 1
                if observed != seen:
                    raise ValueError("incomplete draws")
                print(policy, mode, "vs narrow", len(seen), "frames,", sum(counts.values()), "fill changes")


if __name__ == "__main__":
    compare(Path(sys.argv[1]), Path(sys.argv[2]))
