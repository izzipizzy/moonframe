"""Synthetic process provider. Log only local counters and monotonic microseconds."""
import ctypes
import json
import os
import sys
import time

now = ctypes.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore").CACurrentMediaTime
now.restype = ctypes.c_double

with open(os.environ["MF_ECHO"], "x") as log:
    print(json.dumps(dict(add=0)), flush=True)
    for i, line in enumerate(sys.stdin, 1):
        start = int(now()*1e6)
        req = json.loads(line)
        time.sleep(0.065)
        reply = dict(add=i)
        ready = int(now()*1e6)
        print(json.dumps(reply), flush=True)
        print(json.dumps([os.getppid(), os.getpid(), req, reply, start, ready, int(now()*1e6)]),
              file=log, flush=True)
