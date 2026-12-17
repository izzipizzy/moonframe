"""Only run inside a disposable, staged fixture. No event posting or desktop APIs."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

TRACE = re.compile(rb"hardware ([a-z]+) (\d+) (\d+) (\d+) (\d+)")
VIEW = re.compile(rb"checked_view((?: \d+){14})")


def launch(host, first, launch, model):
    row = dict(host=host, first=first, launch=launch, model=model)
    with tempfile.TemporaryDirectory() as state, tempfile.TemporaryFile() as log:
        env = dict(PATH="/usr/bin:/bin", HOME=state, TMPDIR=state, XDG_STATE_HOME=state,
                   XDG_CACHE_HOME=state, MF_FIRST=first, MF_HARDWARE_PROBE="1",
                   DYLD_INSERT_LIBRARIES=str(Path("Probe.dylib").resolve()), RUST_LOG="error")
        app = subprocess.Popen(["./"+host,"--no-user"],stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                               stderr=log,env=env)
        row["pid"] = app.pid
        try:
            deadline = time.monotonic()+8
            while app.poll() is None and time.monotonic() < deadline:
                size = os.fstat(log.fileno()).st_size
                if size > 4000000:
                    break
                if os.pread(log.fileno(),size,0).count(b"checked_view ") >= 13:
                    time.sleep(.75)
                    break
                time.sleep(.05)
            row["exit"] = app.poll()
        finally:
            if app.poll() is None:
                app.terminate()
                try:
                    app.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait(timeout=2)
            app.stdin.close()
        log.seek(0)
        data = log.read(4000001)
        row["bounded"] = len(data) < 4000001
        row["events"] = [[k.decode(),int(n),int(t),int(a),int(b)] for k,n,t,a,b in TRACE.findall(data)]
        row["views"] = [[int(x) for x in v.split()] for v in VIEW.findall(data)]
        row["lines"] = [data.count(b"hardware "),data.count(b"checked_view ")]
    return row


def schedule(batch):
    for index in ([0] if batch == "pilot" else range(1,5)):
        for host in (("gpui","rune") if index in (0,1,4) else ("rune","gpui")):
            yield host, ("ABAB"[index-1] if index else "B"), index


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("batch",choices=["pilot","paired"])
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--dedicated-visible-mac", action="store_true")
    action.add_argument("--validation-guest",action="store_true")
    args = parser.parse_args()
    model = subprocess.check_output(["sysctl","-n","hw.model"],text=True).strip()
    if not re.fullmatch(("VirtualMac" if args.validation_guest else "Mac[A-Za-z]*")+r"\d+,\d+",model):
        raise SystemExit("wrong machine for requested mode")
    subprocess.run(["shasum","-a","256","-c","manifest","compiled"],check=True,stdout=subprocess.DEVNULL)
    with Path(args.batch+".jsonl").open("x") as output:
        for host,first,index in schedule(args.batch):
            trial = launch(host,first,index,model)
            print(json.dumps(trial),file=output,flush=True)
            codes = sorted(set(a for k,n,t,a,b in trial["events"] if k=="code" and a))
            print(host,index,trial["exit"],len(trial["views"]),"views",len(codes),"codes",
                  [view[:6] for view in trial["views"][:3]],flush=True)
            if trial["exit"] is not None or len(trial["views"]) != 13 or len(codes) != 12:
                if args.batch != "pilot":
                    raise SystemExit("incomplete change sequence")


if __name__=="__main__":
    main()
