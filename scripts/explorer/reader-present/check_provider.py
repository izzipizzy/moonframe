"""Exercise the staged pulse process over real pipes, including early EOF."""
import json
from pathlib import Path
import subprocess
import sys
import time

if not __debug__:
    raise SystemExit("enable assertions")
folder = Path(sys.argv[1])/"package/app/providers/pulse"
for limit in (1,11):
    with subprocess.Popen(["/usr/bin/python3","-IB","pulse.py"], cwd=folder, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as child:
        try:
            seen = []
            start = time.monotonic_ns()
            for index in range(1,limit+1):
                line = child.stdout.readline()
                receipt = json.loads(line)
                assert receipt == {"step":index}
                seen.append([index,time.monotonic_ns()-start])
            assert child.poll() is None
            child.stdin.close()
            assert child.wait(timeout=2) == 0 and child.stdout.read() == ""
            print(json.dumps(dict(limit=limit,received=seen,eof=True)))
        finally:
            if child.poll() is None:
                child.kill()
