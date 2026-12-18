"""Run only inside the isolated 1280x720 point macOS guest. Posts real clicks."""

import argparse
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import time


class Usage(c.Structure):
    # Darwin sys/resource.h rusage_info_v0
    _fields_ = [("uuid", c.c_ubyte * 16)] + [
        (name, c.c_uint64) for name in
        "user system package interrupt pageins wired resident footprint start exit".split()
    ]


def usage(pid):
    info = Usage()
    if c.CDLL(None, use_errno=True).proc_pid_rusage(pid, 0, c.byref(info)):
        raise OSError(c.get_errno(), "proc_pid_rusage")
    return info


def receive(child, tag):
    if not select.select([child.stdout], [], [], 12)[0]:
        raise TimeoutError(tag)
    line = child.stdout.readline().strip()
    if not line or not line.startswith(tag):
        raise ValueError((tag, line, child.poll()))
    return line[len(tag):].split()


def send(child, message):
    print(message, file=child.stdin, flush=True)


def trial(host, inspect, clicks, clock):
    with tempfile.TemporaryDirectory() as state, subprocess.Popen(
        ["./marker"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
    ) as probe:
        receive(probe, "ready")
        env = dict(os.environ, XDG_STATE_HOME=state, XDG_CACHE_HOME=state,
                   MOONFRAME_INBOX_ACTIONS="read,inspect" if inspect else "read", RUST_LOG="error")
        env.pop("MOONFRAME_INBOX_EDIT", None)
        start = int(clock() * 1e6)
        with subprocess.Popen(["./" + host, "--no-user"], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as app:
            try:
                visible, x, y = map(int, receive(probe, "marker "))
                if visible <= start:
                    raise ValueError("pre-launch marker")
                send(app, '{"method":"describe"}')
                if not select.select([app.stdout], [], [], 8)[0]:
                    raise TimeoutError("describe")
                reply = json.loads(app.stdout.readline())
                if (reply["inspection_enabled"] is not inspect or reply["action_permission"] != "read"
                        or any(r["method"] == "explain" for r in reply["requests"]) != inspect):
                    raise ValueError(reply)
                time.sleep(1)
                begin = int(clock() * 1e6)
                before = usage(app.pid)
                time.sleep(2)
                after = usage(app.pid)
                end = int(clock() * 1e6)
                events = []
                for i in range(clicks):
                    send(probe, app.pid)
                    try:
                        post, changed = map(int, receive(probe, "click "))
                    except (TimeoutError, ValueError) as error:
                        raise RuntimeError((host, inspect, i, x, y, events)) from error
                    if post <= end or changed <= post:
                        raise ValueError("clock mismatch")
                    events.append([post, changed])
                    time.sleep(0.35)
                return dict(host=host, inspection=inspect, pid=app.pid, start_us=start,
                            visible_us=visible, x=x, y=y, idle_start_us=begin, idle_end_us=end,
                            interrupt=[before.interrupt, after.interrupt],
                            package=[before.package, after.package], clicks_us=events)
            finally:
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        app.kill()
                probe.stdin.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", choices=["gpui", "rune"])
    parser.add_argument("arm", choices=["read", "inspect"])
    parser.add_argument("--clicks", type=int, default=6)
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated VirtualMac guest required")
    quartz = c.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore")
    quartz.CACurrentMediaTime.restype = c.c_double
    digest = hashlib.sha256(Path(args.host).read_bytes()).hexdigest()
    result = trial(args.host, args.arm == "inspect", args.clicks, quartz.CACurrentMediaTime)
    print(json.dumps(dict(sha256=digest, **result)))


if __name__ == "__main__":
    main()
