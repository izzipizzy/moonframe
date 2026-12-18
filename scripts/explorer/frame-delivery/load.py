"""Wrap one guest batch on the Mac host, logging load and aggregate CPU counters."""
import ctypes as c
import json
import os
from pathlib import Path
import subprocess
import sys
import time

lib = c.CDLL(None)
host = lib.mach_host_self()
counts = (c.c_uint32 * 4)()
size = c.c_uint32(4)


def record():
    start = time.monotonic_ns()
    if lib.host_statistics(host, 3, counts, c.byref(size)) or size.value != 4:
        raise RuntimeError("HOST_CPU_LOAD_INFO")
    return dict(epoch_us=time.time_ns() // 1000, load=os.getloadavg(), ticks=list(counts),
                cores=os.cpu_count(), monotonic_ns=start, end_ns=time.monotonic_ns())


if __name__ == "__main__":
    with Path(sys.argv[1]).open("x") as f:
        def sample():
            print(json.dumps(record(), separators=(",", ":")), file=f, flush=True)
        sample()
        with subprocess.Popen(sys.argv[2:]) as child:
            while child.poll() is None:
                try:
                    child.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    sample()
            sample()
            raise SystemExit(child.returncode)
