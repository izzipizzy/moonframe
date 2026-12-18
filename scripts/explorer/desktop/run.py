"""Real input. Run only in a reserved VirtualMac in the disposable stage."""

import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager

from first_pixel import explain, pick, request
from measure import receive, send, usage

clock = ctypes.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore").CACurrentMediaTime
clock.restype = ctypes.c_double


def now():
    return int(clock() * 1e6)


def wait_for(path):
    deadline = time.monotonic() + 5
    while not path.exists() or (path.name == "waiting" and not path.stat().st_size):
        if time.monotonic() > deadline:
            raise TimeoutError(path.name)
        time.sleep(.01)
    return now()


@contextmanager
def child(*command, env=None):
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          env=env, text=True) as process:
        try:
            yield process
        finally:
            process.stdin.close()
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    process.kill()


def counter(pid):
    value = usage(pid)
    return dict(us=now(), interrupt=value.interrupt, package=value.package,
                user_ns=value.user, system_ns=value.system)


def idle(pid):
    with child("./access", str(pid)) as observer:
        receive(observer, "ready")
        before = counter(pid)
        time.sleep(1)
        after = counter(pid)
        send(observer, "stop")
        frames = json.loads(" ".join(receive(observer, "")))
        if not frames or frames[0] >= before["us"]:
            raise ValueError("missing initial window sample")
        return dict(before=before, after=after, complete_us=frames)


def launch(host, active, stalled, clicks):
    digest = hashlib.sha256(Path(host).read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory() as state, child("./pick") as observer:
        receive(observer, "ready")
        root = Path(state)
        os.mkfifo(root / "pipe")
        env = dict(os.environ, DESKTOP_GATE=state, XDG_CACHE_HOME=state, XDG_STATE_HOME=state,
                   RUST_LOG="error", MOONFRAME_INBOX_ACTIONS="read,inspect")
        env.pop("MOONFRAME_INBOX_EDIT", None)
        start = now()
        with child("./" + host, "--no-user", env=env) as app:
            visible, x, y = map(int, receive(observer, "marker "))
            waiting = wait_for(root / "waiting")
            worker = int((root / "waiting").read_text())

            def release():
                os.kill(worker, 0)
                if (root / "received").exists():
                    raise ValueError("early completion")
                with (root / "pipe").open("w") as gate:
                    released = now()
                    gate.write("go")
                return [released, wait_for(root / "received")]

            if not stalled:
                gate = release()
            if not request(app, "describe")["inspection_enabled"]:
                raise ValueError("missing inspection")
            time.sleep(.6)
            rest = idle(app.pid)
            target = pick(app, observer)
            traces = []
            for _ in range(clicks):
                send(observer, app.pid)
                receive(observer, "posted")
                requests = []
                if active:
                    for index in range(3):
                        if index:
                            time.sleep(.01)
                        requests.append(explain(app, target, clock))
                post, frames = receive(observer, "trace ")
                traces.append(dict(post=int(post), frames=json.loads(frames), requests=requests))
                time.sleep(.15)
            if stalled:
                gate = release()
            return dict(host=host, active=active, stalled=stalled, pid=app.pid,
                        sha256=digest, start=start, visible=visible, x=x, y=y,
                        worker=worker, waiting=waiting, gate=gate, idle=rest, traces=traces)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("block", type=int)
    parser.add_argument("--clicks", type=int, default=9)
    parser.add_argument("--pilot", action="store_true")
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Reserved guest required")
    hosts = ["gpui", "rune"]
    if args.block % 2:
        hosts.reverse()
    arms = [(False, False), (True, False), (True, True), (False, True)]
    for host in hosts:
        for i in range(4):
            active, stalled = arms[(i + args.block) % 4]
            if args.pilot and not (active and stalled):
                continue
            print(host, active, stalled, file=sys.stderr, flush=True)
            row = launch(host, active, stalled, args.clicks)
            print(json.dumps(dict(block=args.block, **row), separators=(",", ":")), flush=True)
