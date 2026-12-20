"""Run in the isolated, authorized macOS guest in the staged directory."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

from measure import receive, send
from run_native import anchor, child

HOST = {"gpui": "gpui", "rune": "rune", "defer": "rune",
        "control": "rune-control", "instant": "rune-control"}


def trial(arm, delay):
    host = HOST[arm]
    row = dict(arm=arm, host=host, delay_ms=delay,
               sha256=hashlib.sha256(Path(host).read_bytes()).hexdigest())
    with tempfile.TemporaryDirectory() as state, tempfile.TemporaryFile() as log:
        env = dict(os.environ, XDG_STATE_HOME=state, XDG_CACHE_HOME=state,
                   RUST_LOG="error,moonframe::interaction=trace")
        for key in ("MF_DEFER_DEMOS", "MOONFRAME_RUNE_GALLERY", "MOONFRAME_CAPTURE_DELAY",
                    "MOONFRAME_INBOX_ACTIONS", "MOONFRAME_INBOX_EDIT", "MOONFRAME_INSTANT_LIST"):
            env.pop(key, None)
        if arm in ("defer", "control", "instant"):
            env["MF_DEFER_DEMOS"] = "1"
        if arm == "instant":
            env["MOONFRAME_INSTANT_LIST"] = "1"
        try:
            with child("./pixel") as observer:
                receive(observer, "ready")
                row["start"] = anchor()
                with child("./" + host, "--no-user", env=env, stderr=log) as app:
                    row["pid"] = app.pid
                    row["marker"] = list(map(int, receive(observer, "marker ")))
                    row["callback"] = anchor()
                    if delay:
                        time.sleep(delay / 1000)
                    row["request"] = anchor()
                    send(observer, app.pid)
                    post, samples = receive(observer, "trace ")
                    row["end"] = anchor()
                    row["post"] = int(post)
                    row["frames"] = json.loads(samples)
        except Exception as error:
            row["failure"] = str(error)
            raise
        finally:
            log.seek(0)
            trace = log.read().decode(errors="replace")
            row["startup"] = [(int(t), name) for t, name in re.findall(r"startup (\d+) (\w+)", trace)]
            row["marks"] = [(int(t), stage, owner) for t, stage, owner in
                            re.findall(r"interaction (\d+) (build|built|submitted|send|settled) (\S+)", trace)]
            print(json.dumps(row, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arms", nargs="+", choices=HOST)
    parser.add_argument("--delay", type=int, choices=(0, 1000), default=0)
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    for arm in args.arms:
        trial(arm, args.delay)
