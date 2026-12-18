"""Run only in the reserved guest. Keep only synthetic receipts and probe events."""
import hashlib
import json
from pathlib import Path
import subprocess
import threading
import time

assert subprocess.check_output(["sysctl","-n","hw.model"]).startswith(b"VirtualMac")
names = {"Back","Front","Custom","Explicit","Shield","Shared","Glass","Parent","Child"}

def digest(name):
    return hashlib.sha256(Path(name).read_bytes()).hexdigest()

def trial(arm):
    result = dict(arm=arm, binary=digest(arm), probe=digest("probe"), receipts=[],
                  os=subprocess.check_output(["sw_vers","-productVersion"],text=True).strip())
    with subprocess.Popen(["./"+arm], stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True) as app:
        def collect():
            for line in app.stdout:
                name=line.strip().removeprefix("receipt ")
                if name in names:
                    result["receipts"].append([time.time_ns()//1000,name])
        reader=threading.Thread(target=collect)
        reader.start()
        try:
            time.sleep(1.5)
            if app.poll() is not None:
                result["early_exit"]=app.returncode
            else:
                p=subprocess.run(["./probe",str(app.pid)],capture_output=True,text=True,timeout=30)
                result.update(status=p.returncode,events=json.loads(p.stdout or "[]"))
                time.sleep(0.35)
                result["alive"]=app.poll() is None
        finally:
            if app.poll() is None:
                app.terminate()
                try:
                    app.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait()
            reader.join(timeout=2)
            errors=app.stderr.read()
            result["stderr_bytes"]=len(errors.encode())
            print(json.dumps(result,separators=(",",":")),flush=True)
    if result.get("status") != 0:
        raise SystemExit(3)

for arm in ("custom","revised"):
    trial(arm)
