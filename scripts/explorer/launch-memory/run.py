"""One guest process per trial. Observe peak RSS separately from sampled residency."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import select
import signal
import subprocess
import tempfile
import time

from measure import receive, send, usage
from run_native import anchor, child

ARMS = ("gpui", "gpui-parallel", "rune", "defer", "rune-parallel")


def order(block):
    # Alternate serial then combined, then combined then serial. Reverse which host leads.
    gpui = list(ARMS[:2])
    rune = list(ARMS[2:])
    if block % 2:
        gpui.reverse()
        rune.reverse()
    return gpui + rune if block % 4 in (0, 3) else rune + gpui


def resident(pid):
    start = anchor()[0]
    info = usage(pid)
    return [start, anchor()[0], info.resident, info.footprint]


def capture(row, app, observer):
    row["pid"] = app.pid
    row["spawned"] = anchor()
    row["rss"] = []
    # Keep the app thread untouched. Sample between waits for the first guest marker.
    deadline = time.monotonic() + 15
    while not select.select([observer.stdout], [], [], 0.01)[0]:
        if time.monotonic() > deadline:
            raise TimeoutError("No launch marker")
        row["rss"].append(resident(app.pid))
    row["marker"] = list(map(int, receive(observer, "marker ")))
    row["callback"] = anchor()
    row["marker_memory"] = resident(app.pid)
    row["request"] = anchor()
    send(observer, app.pid)
    post, frames = receive(observer, "trace ")
    row["post"] = int(post)
    row["frames"] = json.loads(frames)
    row["final_memory"] = resident(app.pid)
    row["end"] = anchor()


def trial(block, arm):
    host = "rune" if arm == "defer" else arm
    row = dict(block=block, arm=arm, host=host,
               sha256=hashlib.sha256(Path(host).read_bytes()).hexdigest())
    with tempfile.TemporaryDirectory() as state, tempfile.TemporaryFile() as log:
        env = dict(os.environ, XDG_STATE_HOME=state, XDG_CACHE_HOME=state,
                   RUST_LOG="error,moonframe::interaction=trace")
        for key in ("MF_DEFER_DEMOS", "MOONFRAME_RUNE_GALLERY", "MOONFRAME_CAPTURE_DELAY",
                    "MOONFRAME_INBOX_EDIT", "MOONFRAME_INBOX_ACTIONS", "MOONFRAME_INSTANT_LIST"):
            env.pop(key, None)
        if arm == "defer":
            env["MF_DEFER_DEMOS"] = "1"
        try:
            with child("./pixel") as observer:
                receive(observer, "ready")
                row["start"] = anchor()
                with subprocess.Popen(["./" + host, "--no-user"], env=env, stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, stderr=log) as app:
                    try:
                        capture(row, app, observer)
                    finally:
                        # wait4 must reap this PID before Popen.wait or poll consumes its rusage.
                        try:
                            os.kill(app.pid, signal.SIGTERM)
                        except ProcessLookupError:
                            pass
                        pid, status, stats = os.wait4(app.pid, 0)
                        app.returncode = os.waitstatus_to_exitcode(status)
                        row["exit"] = [pid, app.returncode, int(stats.ru_maxrss),
                                       stats.ru_utime, stats.ru_stime]
        except Exception as error:
            row["failure"] = str(error)
            raise
        finally:
            log.seek(0)
            trace = log.read().decode(errors="replace")
            row["startup"] = [(int(t), phase) for t, phase in re.findall(r"startup (\d+) (\w+)", trace)]
            row["marks"] = [(int(t), stage, scope) for t, stage, scope in
                            re.findall(r"interaction (\d+) (build|built|submitted|send|settled) (\S+)", trace)]
            print(json.dumps(row, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("blocks", type=int, nargs="+")
    parser.add_argument("--only", choices=ARMS, nargs="+")
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    for block in args.blocks:
        for arm in args.only or order(block):
            trial(block, arm)
