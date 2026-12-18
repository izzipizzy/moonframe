"""Use only in the private macOS guest with the launch-memory stage."""
import argparse
from pathlib import Path
import subprocess

from dispatch import with_delay

HOSTS = ("rune-parallel", "gpui-parallel")
# Each host has an immediate, delayed and uninstrumented immediate launch per block.
CELLS = [(h, wait, hook) for wait, hook in ((0, True), (1000, True), (0, False)) for h in HOSTS]


def order(block):
    if block == -1:
        return CELLS[:2]
    return [CELLS[(block + i) % len(CELLS)] for i in (0, 1, 5, 2, 4, 3)]


def staged(source):
    source = with_delay(source)
    for old, new in [
        ("def trial(block, arm, delay_ms):", "def trial(block, arm, delay_ms, hook):"),
        ("dict(delay_ms=delay_ms,", "dict(hook=hook, delay_ms=delay_ms,"),
        ('        if arm == "defer":',
         '''        if hook:
            env["MF_FIXTURE_RECEIPT"] = "1"
            env["DYLD_INSERT_LIBRARIES"] = str(Path("Receipt.dylib").resolve())
        if arm == "defer":'''),
        ('            print(json.dumps(row,',
         '''            row["receipts"] = [list(map(int, line.split()[1:])) for line in trace.splitlines()
                               if line.startswith("mf_receipt ")]
            print(json.dumps(row,'''),
    ]:
        if source.count(old) != 1:
            raise ValueError(old)
        source = source.replace(old, new)
    return source


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("blocks", nargs="+", type=int, choices=range(-1, 6))
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    output = Path("delivery_trial.py")
    code = staged(Path("run.py").read_text())
    if not output.exists():
        output.write_text(code)
    if output.read_text() != code:
        raise ValueError("Different guest driver")
    from delivery_trial import trial
    for block in args.blocks:
        for cell in order(block):
            trial(block, *cell)
