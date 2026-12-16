"""Authorized guest only. Run from the private stage."""

import argparse
from contextlib import contextmanager
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

from measure import receive

clock = ctypes.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore").CACurrentMediaTime
clock.restype = ctypes.c_double


def anchor():
    return [int(clock() * 1e6), time.time_ns() // 1000, int(clock() * 1e6)]


@contextmanager
def child(*args, **kwargs):
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, **kwargs) as p:
        try:
            yield p
        finally:
            p.stdin.close()
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    p.kill()


def sample(host, launch):
    digest = hashlib.sha256(Path(host).read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryFile() as log:
        events = Path(tmp) / "events"
        env = dict(os.environ, NATIVE_EVENTS=str(events), XDG_CACHE_HOME=tmp, XDG_STATE_HOME=tmp,
                   RUST_LOG="error,moonframe::interaction=trace" if launch else "error")
        result = dict(host=host, sha256=digest)
        if launch:
            with child("./marker") as observer:
                receive(observer, "ready")
                result["start"] = anchor()
                with child("./" + host, "--no-user", env=env, stderr=log) as app:
                    result["pid"] = app.pid
                    result["spawned"] = anchor()
                    result["marker"] = list(map(int, receive(observer, "marker ")))
                    result["callback"] = anchor()
                    time.sleep(1)
                    result["idle"] = anchor()
                    time.sleep(1)
                    result["end"] = anchor()
            log.seek(0)
            result["marks"] = [[int(t), stage, renderer] for t, stage, renderer in
                               re.findall(r"interaction (\d+) (build|built|submitted) (gpui|rune)",
                                          log.read().decode(errors="replace"))]
        else:
            with child("./" + host, "--no-user", env=env) as app:
                result["pid"] = app.pid
                time.sleep(1.5)
                result["probe"] = json.loads(subprocess.check_output(["./probe", str(app.pid)], timeout=45))
                time.sleep(.5)
                result["events"] = [json.loads(s) for s in events.read_text().splitlines()]
        print(json.dumps(result, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hosts", nargs="+", choices=["gpui", "rune", "rune-fixed"])
    parser.add_argument("--launch", action="store_true")
    args = parser.parse_args()
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    root = Path("app")
    if args.launch:
        root.rename("controls")
        root.mkdir()
        (root / "main.luau").write_text('''return mod {
    styles = { [".marker"] = { background = "#ff00ff" } },
    view = function() return ui.column { grow = true, class = "marker" } end,
}''')
    try:
        for host in args.hosts:
            sample(host, args.launch)
    finally:
        if args.launch:
            (root / "main.luau").unlink()
            root.rmdir()
            Path("controls").rename(root)
