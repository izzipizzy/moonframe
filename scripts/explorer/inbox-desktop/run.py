"""Capture a scripted review in a private macOS guest, retaining partial results."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import time


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def journey():
    yield "reply", "connected | disposable Inbox | component-wide draft prefix | click a conversation, then enter preview"
    yield "capture", "opened"
    yield "click", "Kai Chen"
    yield "capture", "initial"
    for n in range(1, 5):
        old, new = '"Draft: "', '"Unsent draft: "'
        direction = "undo" if n == 4 else "apply"
        if n == 4:
            old, new = new, old
            yield "click", "Amir Hassan"
            yield "capture", "selected"
        yield "command", "undo" if n == 4 else "preview"
        yield "reply", (f"ready {n} {direction} {old} -> {new} | component-wide draft prefix"
                        f" | approve {n} or decline {n}")
        if n == 2:
            yield "click", "Nora Bell"
            yield "capture", "changed"
        yield "command", "decline 1" if n == 1 else f"approve {n}"
        if n < 3:
            yield "reply", "declined 1" if n == 1 else "stale 2"
            yield "capture", "declined" if n == 1 else "stale"
        else:
            yield "reply", f"written {n} | status checks the watcher reload"
            yield "command", "status"
            yield "reply", "loaded original" if n == 4 else "loaded applied"
            yield "capture", "restored" if n == 4 else "applied"
    yield "click", "Nora Bell"
    yield "capture", "reselected"


def response(app):
    until = time.monotonic() + 10
    while select.select([app.stdout], [], [], max(0, until - time.monotonic()))[0]:
        line = app.stdout.readline(4096)
        if not line:
            raise RuntimeError("example exited")
        if line.startswith(b"review "):
            return line.decode().rstrip()[7:]
    raise TimeoutError("no review response")


def drive(app, folder, log):
    start = time.monotonic_ns()
    for kind, value in journey():
        event = dict(kind=kind, value=value)
        if kind == "command":
            if value == "status":
                time.sleep(1)
            event["us"] = (time.monotonic_ns() - start) // 1000
            app.stdin.write((value + "\n").encode())
            app.stdin.flush()
        elif kind == "reply":
            event["value"] = response(app)
        else:
            time.sleep(0.45)
            obs = subprocess.run(["./observe", str(app.pid), value if kind == "click" else kind],
                                 stdout=subprocess.PIPE, timeout=20, check=False)
            if obs.returncode:
                log.append(dict(failed=kind, code=obs.returncode))
                raise RuntimeError("observer failed")
            if kind == "click":
                event["point"] = json.loads(obs.stdout)
            else:
                if not obs.stdout.startswith(b"\x89PNG\r\n\x1a\n"):
                    raise ValueError("invalid image")
                path = folder / f"{value}.png"
                with path.open("xb") as f:
                    f.write(obs.stdout)
                event["sha256"] = digest(path)
        if "us" not in event:
            event["us"] = (time.monotonic_ns() - start) // 1000
        log.append(event)
        if event["value"] != value:
            raise ValueError("unexpected reply")
        if kind == "reply" and value.startswith("connected"):
            time.sleep(1.2)


def capture(host, folder):
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("requires a macOS guest")
    folder.mkdir()
    binary = "./inbox-" + host
    record = dict(host=host, binary=digest(binary), observer=digest("observe"), driver=digest(__file__),
                  events=[], complete=False)
    with tempfile.TemporaryDirectory() as tmp, (folder / "stderr.log").open("xb") as errors:
        env = dict(os.environ, TMPDIR=tmp, XDG_CACHE_HOME=tmp, XDG_STATE_HOME=tmp, RUST_LOG="error")
        with subprocess.Popen([binary, "--no-user"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=errors, env=env, bufsize=0) as app:
            try:
                drive(app, folder, record["events"])
                record["complete"] = app.poll() is None
            finally:
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        app.kill()
                with (folder / "trace.json").open("x") as f:
                    print(json.dumps(record, indent=2), file=f)
    if not record["complete"]:
        raise SystemExit("incomplete journey")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", choices=("gpui", "rune"))
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    capture(args.host, args.out)
