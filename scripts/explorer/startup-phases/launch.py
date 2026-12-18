"""Private VirtualMac stage. One JSON record per fresh process, including failed attempts."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

from measure import receive, send, usage
from run_native import anchor, child

ARMS = ["gpui", "rune", "defer"]


def sample(arm, click):
    host = "rune" if arm == "defer" else arm
    digest = hashlib.sha256(Path(host).read_bytes()).hexdigest()
    row = dict(arm=arm, sha256=digest, click=click)
    with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryFile() as log:
        env = dict(os.environ, XDG_CACHE_HOME=tmp, XDG_STATE_HOME=tmp,
                   RUST_LOG="error,moonframe::interaction=trace")
        for key in ("MF_DEFER_DEMOS", "MOONFRAME_RUNE_GALLERY", "MOONFRAME_INBOX_EDIT",
                    "MOONFRAME_INBOX_ACTIONS", "MOONFRAME_CAPTURE_DELAY"):
            env.pop(key, None)
        if arm == "defer":
            env["MF_DEFER_DEMOS"] = "1"
        try:
            with child("./immediate" if click else "./marker") as observer:
                receive(observer, "ready")
                row["start"] = anchor()
                with child("./" + host, "--no-user", env=env, stderr=log) as app:
                    row["spawned"] = anchor()
                    row["pid"] = app.pid
                    row["marker"] = list(map(int, receive(observer, "marker ")))
                    row["callback"] = anchor()
                    if click:
                        send(observer, app.pid)
                        row["response"] = list(map(int, receive(observer, "click ")))
                    else:
                        time.sleep(1)
                        before = usage(app.pid)
                        row["idle"] = anchor()
                        time.sleep(1)
                        row["end"] = anchor()
                        after = usage(app.pid)
                        for key in ("user", "system", "interrupt", "package"):
                            row[key] = [getattr(u, key) for u in (before, after)]
        except Exception as error:
            row["failure"] = str(error)
            raise
        finally:
            log.seek(0)
            trace = log.read().decode(errors="replace")
            row["startup"] = [(int(t), phase) for t, phase in re.findall(r"startup (\d+) (\w+)", trace)]
            row["marks"] = [(int(t), stage, owner) for t, stage, owner in
                            re.findall(r"interaction (\d+) (build|built|submitted|send|settled) (\S+)", trace)]
            print(json.dumps(row, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arms", nargs="+", choices=ARMS)
    parser.add_argument("--click", action="store_true")
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    root = Path("app")
    root.mkdir()
    try:
        shutil.copy("fixtures/click.luau" if args.click else "fixtures/minimal.luau", root / "main.luau")
        for arm in args.arms:
            sample(arm, args.click)
    finally:
        (root / "main.luau").unlink()
        root.rmdir()
