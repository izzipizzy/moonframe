"""Run only on the reserved disposable VirtualMac."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import tempfile

assert subprocess.check_output(["sysctl","-n","hw.model"]).startswith(b"VirtualMac")
for arm in ("stock", "prior", "revised"):
    with tempfile.TemporaryDirectory() as state:
        env = dict(os.environ, XDG_STATE_HOME=state, XDG_CACHE_HOME=state,
                   MOONFRAME_GESTURE_GUEST="1", RUST_LOG="error")
        row = dict(arm=arm, os=subprocess.check_output(["sw_vers","-productVersion"],text=True).strip(),
                   binary=hashlib.sha256(Path(arm).read_bytes()).hexdigest(),
                   probe=hashlib.sha256(Path("probe").read_bytes()).hexdigest(),
                   fixture=hashlib.sha256(Path("app/main.luau").read_bytes()).hexdigest())
        with subprocess.Popen(["./"+arm,"--no-user"], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as app:
            try:
                fd = app.stdin.fileno()
                proc = subprocess.run(["./probe",str(app.pid),str(fd)], capture_output=True,
                                      pass_fds=(fd,),timeout=48)
                row.update(status=proc.returncode, events=json.loads(proc.stdout or "[]"),
                           alive=app.poll() is None, stderr_bytes=len(proc.stderr))
            finally:
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        app.kill()
                        app.wait(timeout=2)
                print(json.dumps(row,separators=(",",":")),flush=True)
        if row.get("status") != 0:
            raise SystemExit(1)
