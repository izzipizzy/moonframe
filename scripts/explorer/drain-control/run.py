"""Paired, order-balanced service times within each guest block."""
import os
import subprocess
import sys

SERVICES = (8, 65)
ARMS = ("base", "candidate")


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

    for block in map(int, sys.argv[1:]):
        for arm, service in order(block):
            os.environ["MF_SERVICE_MS"] = str(service)
            trial(block, "rune-" + arm + "-parallel", 250, "trace", 12000)
