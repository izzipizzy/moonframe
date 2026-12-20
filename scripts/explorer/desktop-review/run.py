"""Drive an isolated Cairn reviewer in a reserved VirtualMac. Keep partial runs."""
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


def journey(app, record, folder):
    start = time.monotonic_ns()

    def note(**item):
        record["events"].append(dict(us=(time.monotonic_ns() - start) // 1000, **item))

    def observe(action, name=None):
        result = subprocess.run(["./observe", str(app.pid), action], stdout=subprocess.PIPE,
                                timeout=10, check=False)
        if result.returncode:
            note(failed=action, code=result.returncode)
            raise RuntimeError("observer failed")
        if name is None:
            note(keys=action)
            time.sleep(0.5)
            return
        if not result.stdout.startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError("invalid capture")
        path = folder / f"{name}.png"
        with path.open("xb") as f:
            f.write(result.stdout)
        note(capture=name, sha256=digest(path))

    def request(command, expected):
        if command:
            note(command=command)
            app.stdin.write((command + "\n").encode())
            app.stdin.flush()
        until = time.monotonic() + 10
        while select.select([app.stdout], [], [], max(0, until - time.monotonic()))[0]:
            line = app.stdout.readline(4096)
            if not line:
                raise RuntimeError("example exited")
            if not line.startswith(b"review "):
                continue
            response = line.decode().rstrip()[7:]
            note(reply=response)
            if response == expected or response.startswith(expected + " "):
                return
            raise RuntimeError("unexpected response")
        raise TimeoutError("no response")

    request(None, "connected")
    time.sleep(1.5)
    observe("capture", "instructions")
    observe("open")
    observe("exp")
    observe("capture", "initial")
    request("preview", "ready 1 apply")
    request("decline 1", "declined 1")
    request("preview", "ready 2 apply")
    observe("o")
    observe("capture", "stale")
    request("approve 2", "stale 2")
    request("preview", "ready 3 apply")
    request("approve 3", "written 3")
    time.sleep(1)
    request("status", "loaded applied")
    observe("rt")
    observe("capture", "applied")
    request("undo", "ready 4 undo")
    request("approve 4", "written 4")
    time.sleep(1)
    request("status", "loaded original")
    observe("s")
    observe("capture", "restored")
    if app.poll() is not None:
        raise RuntimeError("exited before final observation")
    record["complete"] = True


def capture(host, folder):
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("requires an isolated macOS guest")
    folder.mkdir()
    binary = "./cairn-" + host
    record = dict(host=host, binary=digest(binary), observer=digest("observe"),
                  driver=digest(__file__), start=time.time_ns() // 1000, events=[], complete=False)
    with tempfile.TemporaryDirectory() as tmp, (folder / "stderr.log").open("xb") as errors:
        env = dict(os.environ, TMPDIR=tmp, XDG_CACHE_HOME=tmp, XDG_STATE_HOME=tmp, RUST_LOG="error")
        with subprocess.Popen([binary, "--no-user"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=errors, env=env, bufsize=0) as app:
            try:
                journey(app, record, folder)
            except Exception as exc:
                record["failure"] = type(exc).__name__
            finally:
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        app.kill()
                record["ended"] = time.time_ns() // 1000
                with (folder / "trace.json").open("x") as f:
                    print(json.dumps(record, indent=2), file=f)
    if not record["complete"]:
        raise SystemExit("failed, inspect private trial before repeating")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", choices=("gpui", "rune"))
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    capture(args.host, args.out)
