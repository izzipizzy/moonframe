"""Record one fresh process. Only --relay enables the human gate."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

import review


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renderer", choices=["rune", "gpui"])
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--relay", type=Path)
    args = parser.parse_args()
    env = os.environ.copy()
    env.pop("MF_MOUNTED_REVIEW", None)
    if args.relay:
        env["MF_MOUNTED_REVIEW"] = str(args.relay.resolve())
    prefix = "tests" if args.renderer == "rune" else "e2e"
    test = prefix + "::command_palette::journey::mounted::mounted_review"
    files = [
        "scripts/explorer/mounted-review/review.py",
        "scripts/explorer/mounted-review/record.py",
        "crates/moonframe/src/e2e/palette_mounted.rs",
        "crates/moonframe/src/e2e/command_palette/mounted.rs",
        "crates/moonframe-rune/src/tests/command_palette/mounted.rs",
    ]
    record = dict(renderer=args.renderer, test=test, mode="relay" if args.relay else "scripted",
                  executable_sha256=review.digest(args.binary.read_bytes()),
                  sha256={f: review.digest((review.ROOT / f).read_bytes()) for f in files},
                  request=review.request())
    with args.output.open("x") as out:
        start = time.monotonic()
        result = subprocess.run([args.binary.resolve(), "--exact", test, "--nocapture",
                                 "--test-threads=1"], cwd=review.ROOT, env=env,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                                timeout=90)
        record["elapsed_s"] = time.monotonic() - start
        record["output"] = result.stdout.replace(str(review.ROOT), "<repo>")
        record["returncode"] = result.returncode
        if args.relay:
            record["relay"] = {p.name: review.load(p)
                               for p in args.relay.glob(f"live-{args.renderer}-*.json")}
        json.dump(record, out, indent=2)
        out.write("\n")
    print(record["output"])
    if result.returncode or "1 passed" not in result.stdout:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
