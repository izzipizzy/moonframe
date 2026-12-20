"""Two bursts of eight positions. No schedule feedback from the worker or app."""
import os
import subprocess
import sys

LANES = [1, 12, 4, 15, 7, 10, 2, 13, 6, 11, 3, 16, 8, 9, 5, 14]
OFFSETS = [30000 + (i // 8) * 1500000 + (i % 8) * 45000 for i in range(len(LANES))]
SERVICES = (8, 65)
ARMS = ("base", "candidate")
BATCHES = {"pilot": [-1], "first": [0, 1], "second": [2, 3], "third": [4, 5]}


def order(block):
    services = SERVICES if block % 2 == 0 else SERVICES[::-1]
    for service in services:
        arms = ARMS if (block + SERVICES.index(service)) % 2 == 0 else ARMS[::-1]
        for arm in arms:
            yield arm, service


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    from run_window import trial

    for block in BATCHES[sys.argv[1]]:
        for arm, service in order(block):
            os.environ["MF_SERVICE_MS"] = str(service)
            trial(block, "rune-" + arm + "-parallel", 250, "trace", 12000)
