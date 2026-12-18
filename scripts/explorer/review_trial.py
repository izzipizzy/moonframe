"""Exercise host approval and two competing edits in disposable projects."""

import argparse
import csv
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
CASES = {
    "--trial": ("Ok(())", "Semibold"),
    "--trial-conflict": ("Err(Conflict)", "Bold"),
    "--trial-replaced": ("Ok(())", "Bold"),
}


def collect(binary: Path, repeats: int) -> None:
    source = ROOT / "app/mods/devtools/main.luau"
    original = source.read_bytes()

    def invoke(flag: str, decision: str) -> str:
        result = subprocess.run(
            [binary, flag], text=True, input=decision, capture_output=True, timeout=30
        )
        if source.read_bytes() != original:
            raise RuntimeError("checkout changed during trial")
        if result.returncode:
            raise RuntimeError(result.stderr)
        if not decision.startswith("approve"):
            if result.stdout or "Discarded." not in result.stderr:
                raise RuntimeError("rejection did not discard the proposal")
        return result.stdout.strip()

    invoke("--trial", "no\n")
    invoke("--trial", "")
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(
        ["run", "case", "receipt", "weight", "receipt_us", "event_us", "reload_start_us", "reload_end_us"]
    )
    for run in range(repeats):
        for flag, expected in CASES.items():
            line = invoke(flag, "approve\n")
            units, receipt, weight, *elapsed = line.split(",")
            if units != "trial_us" or (receipt, weight) != expected:
                raise RuntimeError(f"{flag} unexpected output {line}")
            accepted, event, start, end = map(int, elapsed)
            if not 0 <= min(accepted, event) <= max(accepted, event) <= start <= end:
                raise RuntimeError(f"{flag} inconsistent timestamps {elapsed}")
            out.writerow([run, flag[2:], receipt, weight, *elapsed])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--repeats", type=int, default=1)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("expected at least one run")
    collect(args.binary.resolve(), args.repeats)
