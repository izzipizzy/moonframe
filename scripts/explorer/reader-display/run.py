"""Guest-only real-window input. Keep numbers and checked counters, never pixels."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import re
import select
import subprocess
import sys
import tempfile
import time

HOSTS = ("gpui", "rune")
CLICKS = 27


def schedule(rounds):
    for launch in rounds:
        for host in HOSTS[::1 if launch % 2 else -1]:
            first = "ABBABAAB"[(launch - 1) % 8]
            if host == "rune":
                first = "B" if first == "A" else "A"
            yield host, first, launch


def receive(proc, tag):
    if not select.select([proc.stdout], [], [], 6)[0]:
        raise TimeoutError("timeout " + tag)
    parts = proc.stdout.readline().strip().split()
    if not parts or parts[0] != tag:
        raise RuntimeError("observer failed at " + tag)
    return [int(s) for s in parts[1:]]


def stop(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=1)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait(timeout=2)


def logs(file):
    # pread preserves the writer's offset and never exposes arbitrary log data.
    n = os.fstat(file.fileno()).st_size
    if n > 4_000_000:
        raise ValueError("excessive diagnostics")
    data = os.pread(file.fileno(), n, 0)
    return [[int(v) for v in item] for item in re.findall(
        rb"checked_view (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+)", data)]


def launch(record, now):
    with tempfile.TemporaryDirectory() as state, tempfile.TemporaryFile() as log:
        env = dict(os.environ, XDG_STATE_HOME=state, XDG_CACHE_HOME=state, RUST_LOG="error")
        for key in ("MOONFRAME_INBOX_EDIT", "MOONFRAME_INBOX_ACTIONS"):
            env.pop(key, None)
        probe = subprocess.Popen(["./marker"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.DEVNULL, text=True)
        app = None
        try:
            record["ready"] = receive(probe, "ready")
            record["start"] = int(now()*1e6)
            binary = record["host"]
            env["MF_FIRST"] = record["first"]
            app = subprocess.Popen(["./" + binary, "--no-user"], env=env, stdin=subprocess.PIPE,
                                   stdout=subprocess.DEVNULL, stderr=log, text=True)
            visible, x, y, *calibration = receive(probe, "marker")
            if x != 640:
                raise ValueError("unexpected initial marker")
            record.update(visible=visible, point=[x, y], marker_clock=calibration)
            time.sleep(.25)
            record["initial"] = logs(log)
            count = len(record["initial"])
            for i in range(CLICKS):
                print(app.pid, file=probe.stdin, flush=True)
                receipt = receive(probe, "click")
                time.sleep(.065)
                after = logs(log)
                record["clicks"].append([receipt, after[count:]])
                count = len(after)
            record["complete"] = app.poll() is None
        finally:
            if app is not None:
                record["exit_before_stop"] = app.poll()
                stop(app)
            stop(probe)
            record["all"] = logs(log)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("rounds", nargs="+", type=int)
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("dedicated guest only")
    now = ctypes.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore").CACurrentMediaTime
    now.restype = ctypes.c_double
    with Path(args.name + ".jsonl").open("x") as output:
        for host, first, run in schedule(args.rounds):
            row = dict(host=host, first=first, launch=run, clicks=[], load=os.getloadavg())
            try:
                launch(row, now)
            except Exception as error:
                row["failure"] = type(error).__name__
                if isinstance(error, (RuntimeError, TimeoutError)):
                    row["where"] = str(error)
            finally:
                print(json.dumps(row), file=output, flush=True)
                print(host, first, run, len(row["clicks"]), len(row.get("all", [])),
                      row.get("where", row.get("failure", "ok")), flush=True)
            if not row.get("complete"):
                raise SystemExit(1)


if __name__ == "__main__":
    main()
