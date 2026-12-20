"""Post tagged inputs only inside a private VirtualMac, recording synthetic app data."""
from pathlib import Path
import ctypes
import json
import os
import re
import subprocess
import sys
import tempfile
import time

# lane 0 opens, 1 increments both windows, 2 requests a process reply, 3 closes.
STEPS = [(0,0),(0,1),(0,1),(1,1),(1,1),(1,2),(0,1),(0,2),(1,1),(1,3),(0,0),(0,1)]
WIDTH = (660,420)
BATCH = {"pilot":[-1], "first":[0,1], "second":[2,3]}


def trial(obj, clock):
    def ask(*args):
        print(*args,file=driver.stdin,flush=True)
        line = driver.stdout.readline()
        if not line:
            raise RuntimeError("driver")
        return list(map(int,line.split()))

    def visible():
        values = ask(0,0,0)
        return [values[i:i+4] for i in range(0,len(values),4)]

    def focus(index):
        width = WIDTH[index]
        outcome = ask(width,0,70 if index == 0 else 770)
        time.sleep(.18)
        geometry = visible()
        obj["focus"].append([index,outcome,geometry])
        if not geometry or geometry[0][1] != width:
            raise RuntimeError("focus")
        time.sleep(.22)

    with tempfile.TemporaryDirectory() as state, tempfile.TemporaryFile() as log:
        path = Path(state)/"echo"
        env = dict(os.environ, XDG_STATE_HOME=state, XDG_CACHE_HOME=state, MF_ECHO=str(path),
                   DYLD_INSERT_LIBRARIES=str(Path("Watch.dylib").resolve()), MF_FIXTURE_STRIPE="1",
                   RUST_LOG="error,moonframe::interaction=trace")
        for name in ("MOONFRAME_INBOX_EDIT","MOONFRAME_INBOX_ACTIONS"):
            env.pop(name,None)
        app = subprocess.Popen(["./"+obj["arm"],"--no-user"],env=env,stdin=subprocess.PIPE,
                               stdout=subprocess.DEVNULL,stderr=log)
        obj["pid"] = app.pid
        driver = subprocess.Popen(["./driver",str(app.pid)],stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE,text=True)
        try:
            for _ in range(100):
                if app.poll() is not None:
                    raise RuntimeError("early exit")
                if visible():
                    break
                time.sleep(.05)
            obj["initial"] = visible()
            time.sleep(.7)
            active = None
            for seq,(which,lane) in enumerate(STEPS,1):
                if active != which:
                    focus(which)
                    active = which
                interval = dict(seq=seq,which=which,lane=lane,windows=visible())
                obj["events"].append(interval)
                interval["log_from"] = os.fstat(log.fileno()).st_size
                interval["post"] = ask(WIDTH[which],100+seq,lane)
                if len(interval["post"]) != 3:
                    raise RuntimeError("post")
                time.sleep(.7 if lane in (0,3) else .55)
                interval["end"] = clock()
                interval["log_to"] = os.fstat(log.fileno()).st_size
                interval["after"] = visible()
                if lane in (0,3):
                    active = None
                if seq == 1:
                    if not any(w[1] == WIDTH[1] for w in interval["after"]):
                        raise RuntimeError("open")
                    focus(1)
                    focus(0)
                    active = 0
            time.sleep(.85)
            obj["stop"] = clock()
            obj["alive"] = app.poll() is None
        except RuntimeError as e:
            obj["failure"] = str(e)
        finally:
            for proc in (driver,app):
                if proc.poll() is None:
                    proc.terminate()
                proc.wait(timeout=3)
            obj["exit"] = app.returncode
            text = os.pread(log.fileno(),os.fstat(log.fileno()).st_size,0)
            obj["metal"] = [[k.decode(),int(n),int(t),int(a),int(b)]
                          for k,n,t,a,b in re.findall(rb"submit (\w+) (\d+) (\d+) (\d+) (\d+)",text)]
            obj["lines"] = text.count(b"submit ")
            obj["reads"] = [list(map(int,v.split())) for v in re.findall(rb"checked_view ((?:\d+ ){13}\d+)",text)]
            obj["notify"] = []
            for row in re.finditer(rb"[^\n]*workspace_notify[^\n]*",text):
                plain = re.sub(rb"\x1b\[[0-9;]*m",b"",row[0])
                match = re.search(rb"wake_main\s*=\s*(true|false).*windows\s*=\s*(\d+)",plain)
                if match:
                    obj["notify"].append([row.start(),int(match[1]==b"true"),int(match[2])])
            obj["notify_lines"] = text.count(b"workspace_notify")
            obj["worker"] = [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
            obj["warnings"] = [token for token in ("panicked","assertion failed","failed to load","ERROR")
                               if token.encode() in text]


if __name__=="__main__":
    if not subprocess.check_output(["sysctl","-n","hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("dedicated guest required")
    system = ctypes.CDLL(None)
    clock = system.mach_absolute_time
    clock.restype = ctypes.c_uint64
    scale = (ctypes.c_uint32*2)()
    system.mach_timebase_info(ctypes.byref(scale))
    batch = sys.argv[1]
    with open(batch+".jsonl","x") as out:
        for block in BATCH[batch]:
            for arm in (["after"] if block < 0 else (["before","after"] if block%2==0 else ["after","before"])):
                obj=dict(block=block,arm=arm,events=[],focus=[],timebase=list(scale),start=clock())
                try:
                    trial(obj,clock)
                finally:
                    print(json.dumps(obj,separators=(",",":")),file=out,flush=True)
                    print(block,arm,len(obj["events"]),obj.get("failure","ok"),len(obj.get("worker",[])),flush=True)
                if "failure" in obj:
                    sys.exit(1)
