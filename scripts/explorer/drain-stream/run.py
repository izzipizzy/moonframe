"""Two balanced orders, one guest window per arm and block."""
import subprocess
import sys

LANES = [1, 12, 4, 15, 7, 10, 2, 13, 6, 11, 3, 16, 8, 9, 5, 14]


def order(block):
    pair = ("base", "candidate")
    return pair if block % 2 == 0 else pair[::-1]


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    from run_window import trial

    for block in map(int, sys.argv[1:]):
        for arm in order(block):
            trial(block, "rune-" + arm + "-parallel", 250, "trace", 12000)
