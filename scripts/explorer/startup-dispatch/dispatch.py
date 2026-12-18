"""Stage beside the unchanged launch-memory driver in the dedicated guest."""
import argparse
from pathlib import Path
import subprocess

HOSTS = ("rune-parallel", "defer", "rune", "gpui-parallel")
CELLS = [(arm, delay) for delay in (0, 1000) for arm in HOSTS]


def order(block):
    # Balanced Latin square. Each directed neighbour pair occurs once.
    if block == -1:
        return [("rune-parallel", 0), ("rune-parallel", 1000)]
    return [CELLS[(i + block) % len(CELLS)] for i in (0, 1, 7, 2, 6, 3, 5, 4)]


def with_delay(source):
    replacements = [
        ("def trial(block, arm):", "def trial(block, arm, delay_ms):"),
        ("row = dict(block=block,", "row = dict(delay_ms=delay_ms, block=block,"),
        ('    row["request"] = anchor()',
         '    if row["delay_ms"]:\n        time.sleep(row["delay_ms"] / 1000)\n'
         '    row["request"] = anchor()'),
    ]
    for before, after in replacements:
        if source.count(before) != 1:
            raise ValueError("Unexpected launch-memory driver")
        source = source.replace(before, after)
    return source


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("blocks", type=int, choices=range(-1, 8), nargs="+")
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    staged = Path("dispatch_trial.py")
    source = with_delay(Path("run.py").read_text())
    if not staged.exists():
        staged.write_text(source)
    if staged.read_text() != source:
        raise ValueError("Staged driver mismatch")
    from dispatch_trial import trial
    for index in args.blocks:
        for host, wait in order(index):
            trial(index, host, wait)
