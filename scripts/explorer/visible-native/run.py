"""Run only in a private folder of a reserved macOS guest."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def front():
    return int(subprocess.check_output(["./probe", "0"]))


def run(engine, original, finish):
    if front() != original:
        raise RuntimeError("guest focus changed")
    record = {"engine": engine, "finish": finish}
    with tempfile.TemporaryDirectory() as temp, tempfile.TemporaryFile() as errors:
        receipts = Path(temp) / "receipts"
        env = dict(os.environ, RELAY_GUEST_TEST="1", RELAY_RECEIPTS=str(receipts),
                   XDG_CACHE_HOME=temp, XDG_STATE_HOME=temp, XDG_CONFIG_HOME=temp,
                   HOME=temp, RUST_LOG="error")
        env.pop("RELAY_FINISH_MARK", None)
        if finish:
            env["RELAY_FINISH_MARK"] = "1"
        with subprocess.Popen(["./" + engine + "-parallel", "--no-user"], env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=errors) as app:
            try:
                time.sleep(2)
                if app.poll() is None:
                    probe = subprocess.run(["./probe", str(app.pid)], stdout=subprocess.PIPE, timeout=40)
                    record.update(code=probe.returncode, events=json.loads(probe.stdout or b"[]"))
                    time.sleep(0.3)
                record["alive"] = app.poll() is None
            finally:
                if app.poll() is None:
                    app.terminate()
                    app.wait(timeout=5)
                errors.seek(0)
                record["marks"] = [s.strip() for s in errors.read().decode(errors="replace").splitlines()
                                   if s.startswith("RELAY_MARK ")]
                record["receipts"] = ([json.loads(s) for s in receipts.read_text().splitlines()]
                                      if receipts.exists() else [])
                time.sleep(1)
                record["restored"] = front() == original
                print(json.dumps(record, separators=(",", ":")), flush=True)
    if not record["restored"]:
        raise RuntimeError("guest focus changed")


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit(2)
    if sys.argv[1:] not in (["direct"], ["unmark"]):
        raise SystemExit("choose direct or unmark")
    initial = front()
    for renderer in ("gpui", "rune"):
        run(renderer, initial, sys.argv[1] == "unmark")
