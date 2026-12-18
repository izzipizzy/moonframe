"""One candidate, two serial service targets, with and without tagged motion."""
import os
import subprocess
import sys

CELLS = ((8, 0), (8, 1), (65, 0), (65, 1))
BATCHES = {"pilot": [-1], "first": [0,1], "second": [2,3]}


def order(block):
    if block == -1:
        return CELLS[::-1]
    return [CELLS[(block+i) % len(CELLS)] for i in (0,1,3,2)]


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    from run_window import trial

    for block in BATCHES[sys.argv[1]]:
        for service, motion in order(block):
            os.environ.update(MF_SERVICE_MS=str(service), MF_MOTION=str(motion))
            trial(block, "rune-candidate-parallel", 250, "trace", 12000)
