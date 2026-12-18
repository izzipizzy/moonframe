"""In the reserved guest, launch one fresh synthetic window per observation."""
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


def sample(host, mode):
    binary = "./" + host + "-parallel"
    fixture = Path("app/main.luau")
    fixture.write_bytes(Path("guard.luau" if mode == "guard" else "ime.luau").read_bytes())
    record = dict(host=host, mode=mode, binary=digest(binary), fixture=digest(fixture),
                  driver=digest("probe"), start=time.time_ns() // 1000)
    with tempfile.TemporaryDirectory() as tmp:
        events = Path(tmp) / "receipts"
        env = dict(os.environ, NATIVE_EVENTS=str(events), XDG_CACHE_HOME=tmp, XDG_STATE_HOME=tmp,
                   RUST_LOG="error")
        with subprocess.Popen([binary, "--no-user"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              env=env) as app:
            try:
                record["pid"] = app.pid
                time.sleep(2)
                if app.poll() is not None:
                    raise RuntimeError("application exited at launch")
                # The Swift driver's defer restores input sources before it returns.
                with subprocess.Popen(["./observe", str(app.pid), mode], stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE) as observer:
                    try:
                        if not select.select([observer.stdout], [], [], 10)[0]:
                            raise TimeoutError("observer")
                        record["observerReady"] = observer.stdout.readline().strip() == b"ready"
                        result = subprocess.run(["./probe", str(app.pid), mode],
                                                stdout=subprocess.PIPE, check=False)
                    finally:
                        if observer.poll() is None and not record.get("observerReady"):
                            observer.terminate()
                        try:
                            data, _ = observer.communicate(b"done\n", timeout=8)
                        except subprocess.TimeoutExpired:
                            observer.kill()
                            data, _ = observer.communicate()
                        record["observerStatus"] = observer.returncode
                        record["sample"] = json.loads(data or b"{}")
                record["exit"] = result.returncode
                record["observed"] = json.loads(result.stdout or b"[]")
                time.sleep(0.6)
                record["receipts"] = [json.loads(s) for s in events.read_text().splitlines()] if events.exists() else []
                record["ended"] = time.time_ns() // 1000
                record["alive"] = app.poll() is None
            except Exception as error:
                record["error"] = type(error).__name__
            finally:
                print(json.dumps(record, separators=(",", ":")), flush=True)
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        app.kill()
    if record.get("exit") != 0 or not record.get("alive"):
        raise SystemExit("probe incomplete; inspect retained record before another trial")


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Only a reserved VirtualMac")
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["guard", "quick", "paced"])
    parser.add_argument("hosts", nargs="+", choices=["gpui", "rune"])
    args = parser.parse_args()
    for name in args.hosts:
        sample(name, args.mode)
