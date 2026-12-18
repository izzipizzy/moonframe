"""Run in a private guest directory. Emit synthetic metadata only."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def state():
    return json.loads(subprocess.check_output(["./probe","0","state"]))[0]

def sample(engine, mode):
    binary = "./" + engine + "-parallel"
    record = dict(engine=engine, mode=mode, binary=digest(binary), fixture=digest("app/main.luau"),
                  probe=digest("probe"), initial=state())
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "receipts"
        env = dict(os.environ, NATIVE_EVENTS=str(path), XDG_CACHE_HOME=temp, XDG_STATE_HOME=temp, RUST_LOG="error")
        with subprocess.Popen([binary, "--no-user"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as app:
            try:
                time.sleep(1.8)
                if app.poll() is not None:
                    raise RuntimeError("early exit")
                probe = subprocess.run(["./probe", str(app.pid), mode], check=False, stdout=subprocess.PIPE, timeout=43)
                record.update(code=probe.returncode, events=json.loads(probe.stdout or b"[]"))
                time.sleep(0.5)
                record["receipts"] = [json.loads(s) for s in path.read_text().splitlines()] if path.exists() else []
                record["alive"] = app.poll() is None
            except Exception as error:
                record["error"] = type(error).__name__
            finally:
                record["final"] = state()
                print(json.dumps(record,separators=(",",":")), flush=True)
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        app.kill()
    if record["initial"]["vo"] != record["final"]["vo"] or record.get("code") == 4:
        raise SystemExit(4)

if __name__ == "__main__":
    if not subprocess.check_output(["sysctl","-n","hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit(2)
    mode = sys.argv[1]
    assert mode in ("ax","vo")
    for host in sys.argv[2:]:
        assert host in ("gpui","rune")
        sample(host,mode)
