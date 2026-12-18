"""Paired color transitions in a dedicated VirtualMac. This posts real clicks."""

import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from measure import receive, send


def request(app, method, **fields):
    send(app, json.dumps(dict(method=method, **fields)))
    return json.loads(" ".join(receive(app, "")))


def pick(app, probe):
    for _ in range(2):
        send(probe, app.pid)
        receive(probe, "setup")
        time.sleep(.6)
    status = request(app, "status")
    if status.get("state") != "ready" or not status.get("current"):
        raise ValueError(status)
    target = dict(owner="inbox", action="inbox.open", id="1")
    query = request(app, "query", **target)
    if query["item"]["id"] != target["id"]:
        raise ValueError(query)
    return target


def explain(app, target, clock):
    start = int(clock() * 1e6)
    query = request(app, "query", **target)
    sent = int(clock() * 1e6)
    result = request(app, "explain", revision=query["revision"], **target)
    done = int(clock() * 1e6)
    stale = result == {"error": {"code": "stale"}}
    if not stale and result["observed"]["selected"] != query["item"]["selected"]:
        raise ValueError("explanation did not agree with the query")
    return [start, sent, done, stale]


def trial(host, instant, count, activity=None):
    env = dict(os.environ, MOONFRAME_INBOX_ACTIONS="read,inspect", RUST_LOG="error")
    env.pop("MOONFRAME_INBOX_EDIT", None)
    env.pop("MOONFRAME_INSTANT_LIST", None)
    if instant:
        env["MOONFRAME_INSTANT_LIST"] = "1"
    digest = hashlib.sha256(Path(host).read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory() as state, subprocess.Popen(
        ["./pixel" if activity is None else "./pick"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
    ) as probe:
        receive(probe, "ready")
        env.update(XDG_STATE_HOME=state, XDG_CACHE_HOME=state)
        with subprocess.Popen(["./" + host, "--no-user"], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as app:
            try:
                _, x, y = map(int, receive(probe, "marker "))
                send(app, '{"method":"describe"}')
                reply = json.loads(" ".join(receive(app, "")))
                if (reply["inspection_enabled"] is not True or reply["action_permission"] != "read"
                        or not any(r["method"] == "explain" for r in reply["requests"])):
                    raise ValueError("unexpected grant")
                time.sleep(1)
                if activity is not None:
                    target = pick(app, probe)
                    quartz = ctypes.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore")
                    quartz.CACurrentMediaTime.restype = ctypes.c_double
                traces = []
                for _ in range(count):
                    send(probe, app.pid)
                    if activity is not None:
                        receive(probe, "posted")
                    requests = []
                    if activity:
                        for i in range(3):
                            if i:
                                time.sleep(.01)
                            requests.append(explain(app, target, quartz.CACurrentMediaTime))
                    post, frames = receive(probe, "trace ")
                    traces.append(dict(post=int(post), frames=json.loads(frames)))
                    if activity is not None:
                        traces[-1]["requests"] = requests
                    time.sleep(.15)
                return dict(host=host, instant=instant, sha256=digest, pid=app.pid,
                            x=x, y=y, traces=traces)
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
    parser.add_argument("arms", nargs="+", choices=["gpui", "rune", "control", "instant"])
    parser.add_argument("--pick", choices=["quiet", "active"])
    parser.add_argument("--clicks", type=int, default=8)
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated VirtualMac guest required")
    for arm in args.arms:
        binary = "rune-control" if arm in ("control", "instant") else arm
        activity = None if args.pick is None else args.pick == "active"
        row = trial(binary, arm == "instant", args.clicks, activity)
        if activity is not None:
            row["activity"] = args.pick
        print(json.dumps(row, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    main()
