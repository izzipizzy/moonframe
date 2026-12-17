"""Time the two Studio sources on one GPUI test executable. Use fresh output."""
import argparse
import csv
import gzip
import json
import os
from pathlib import Path
import subprocess
import tempfile


def sources(root):
    return {str(path.relative_to(root)): path.read_text()
            for pattern in ("main.luau", "components/*.luau")
            for path in sorted(root.glob(pattern))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    raw = Path(__file__).resolve().parents[1] / "raw/unified-integrated"
    with gzip.open(raw / "inputs.json.gz", "rt") as f:
        sources_by_arm = json.load(f)
    with tempfile.TemporaryDirectory() as tmp, args.output.open("x") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["block", "order", "arm", "click", "row", "us"])
        for arm in ("previous", "unified"):
            root = Path(tmp, arm)
            (root / "components").mkdir(parents=True)
            for name, source in sources_by_arm[arm].items():
                path = root / name
                if path.parent not in (root, root / "components") or path.suffix != ".luau":
                    raise ValueError(name)
                path.write_text(source)
        for block in range(8):
            arms = ("previous", "unified")
            for order, arm in enumerate(arms if block % 2 == 0 else reversed(arms)):
                env = dict(os.environ, MOONFRAME_STUDIO_SHOTS=tmp,
                           MOONFRAME_STUDIO_INPUT=str(Path(tmp, arm)))
                result = subprocess.run(
                    [args.binary.resolve(), "--exact", "studio_window::inbox_open_cost",
                     "--ignored", "--nocapture", "--test-threads=1"],
                    env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=15)
                rows = [line.split(",")[1:] for line in result.stdout.splitlines()
                        if line.startswith("inbox_open,")]
                if result.returncode or "1 passed" not in result.stdout or len(rows) != 28:
                    raise RuntimeError(result.stdout)
                writer.writerows([block, order, arm, *row] for row in rows)
                out.flush()


if __name__ == "__main__":
    main()
