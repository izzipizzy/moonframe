"""Run in the private VirtualMac stage. Sends real input."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from first_pixel import explain, pick
from measure import receive, send
from run import child, clock, now, wait_for


def snapshot(pid, done, raise_at=None):
    args = ["./peer", str(pid)]
    if raise_at is not None:
        args.append(str(raise_at))
    row = json.loads(subprocess.check_output(args, timeout=6))
    row["us"] = now()
    expected = [255, 255, 0] if done else [0, 0, 255]
    if done is not None and max(abs(x - y) for x, y in zip(row["rgb"], expected)) > 30:
        raise ValueError(row)
    return row


def launch(host, blocked, clicks):
    with tempfile.TemporaryDirectory() as state, child("./pick") as observer:
        receive(observer, "ready")
        root = Path(state)
        os.mkfifo(root / "pipe")
        env = dict(os.environ, DESKTOP_GATE=state, XDG_CACHE_HOME=state, XDG_STATE_HOME=state,
                   RUST_LOG="error", MOONFRAME_INBOX_ACTIONS="read,inspect")
        env.pop("MOONFRAME_INBOX_EDIT", None)
        with child("./" + host, "--no-user", env=env) as app:
            visible, x, y = map(int, receive(observer, "marker "))
            waiting = wait_for(root / "waiting")
            worker = int((root / "waiting").read_text())

            def release():
                os.kill(worker, 0)
                if (root / "received").exists():
                    raise ValueError("early acknowledgement")
                with os.fdopen(os.open(root / "pipe", os.O_WRONLY | os.O_NONBLOCK), "w") as gate:
                    released = now()
                    gate.write("go")
                return [released, wait_for(root / "received")]

            time.sleep(.8)
            opening = snapshot(app.pid, False)
            if not blocked:
                gate = release()
            time.sleep(.7)
            raised = snapshot(app.pid, not blocked, y)
            focus = []
            for _ in range(3):
                time.sleep(1.2)
                focus.append(snapshot(app.pid, not blocked, y))
                if focus[-1]["front"]:
                    break
            else:
                raise ValueError("main window did not rise")
            target = pick(app, observer)
            before = snapshot(app.pid, not blocked)
            if not before["front"]:
                raise ValueError(before)
            traces = []
            for _ in range(clicks):
                send(observer, app.pid)
                receive(observer, "posted")
                requests = []
                for index in range(3):
                    if index:
                        time.sleep(.01)
                    requests.append(explain(app, target, clock))
                post, frames = receive(observer, "trace ")
                traces.append(dict(post=int(post), frames=json.loads(frames), requests=requests))
                time.sleep(.15)
            after = snapshot(app.pid, not blocked)
            if blocked:
                gate = release()
            time.sleep(.7)
            final = snapshot(app.pid, None)
            return dict(host=host, blocked=blocked, pid=app.pid,
                        sha256=hashlib.sha256(Path(host).read_bytes()).hexdigest(),
                        visible=visible, x=x, y=y, worker=worker, waiting=waiting, gate=gate,
                        focus=focus, windows=[opening, raised, before, after, final], traces=traces)


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Reserved guest required")
    block = int(sys.argv[1])
    order = [("gpui", False), ("gpui", True), ("rune", False), ("rune", True)]
    for host, blocked in (reversed(order) if block == 1 else order):
        if block == -1 and not blocked:
            continue
        print(host, blocked, file=sys.stderr, flush=True)
        row = launch(host, blocked, 1 if block == -1 else 6)
        print(json.dumps(dict(block=block, **row), separators=(",", ":")), flush=True)
