"""Separate fresh-process marker and native input probes, after the list study."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from measure import receive
from run import child, now


def extras():
    shell = Path("app/main.luau")
    original = shell.read_bytes()
    providers = Path("app/providers")
    mods = Path("app/mods")
    try:
        mods.rename("held-mods")
        providers.rename("held-providers")
        shell.write_text('''return mod {
    styles = { [".marker"] = { background = "#ff00ff" } },
    view = function() return ui.column { grow = true, class = "marker" } end,
}''')
        for pair in range(6):
            for host in (["gpui", "rune"] if pair % 2 == 0 else ["rune", "gpui"]):
                with tempfile.TemporaryDirectory() as state, child("./pick") as observer:
                    receive(observer, "ready")
                    env = dict(os.environ, XDG_CACHE_HOME=state, XDG_STATE_HOME=state, RUST_LOG="error")
                    start = now()
                    with child("./" + host, "--no-user", env=env) as app:
                        visible, x, y = map(int, receive(observer, "marker "))
                        if visible <= start or app.poll() is not None:
                            raise ValueError("invalid launch")
                        print(json.dumps(dict(host=host, pair=pair, start=start, visible=visible,
                                              x=x, y=y, pid=app.pid, sha256=binary_hash(host))), flush=True)
                time.sleep(.3)
        Path("held-providers").rename(providers)
        shell.write_bytes(Path("native.luau").read_bytes())
        for host in ["gpui", "rune"]:
            with tempfile.TemporaryDirectory() as state:
                env = dict(os.environ, DESKTOP_GATE=state, XDG_CACHE_HOME=state,
                           XDG_STATE_HOME=state, RUST_LOG="error")
                with child("./" + host, "--no-user", env=env) as app:
                    time.sleep(1)
                    result = subprocess.check_output(["./native", str(app.pid)], text=True)
                    time.sleep(.5)
                    events = Path(state) / "events"
                    messages = events.read_text().splitlines() if events.exists() else []
                    print(json.dumps(dict(host=host, native=result.splitlines(), events=messages,
                                          pid=app.pid, sha256=binary_hash(host))), flush=True)
                    if "forbidden" in messages:
                        raise ValueError("disabled action ran")
    finally:
        if Path("held-providers").exists():
            Path("held-providers").rename(providers)
        if Path("held-mods").exists():
            Path("held-mods").rename(mods)
        shell.write_bytes(original)


def binary_hash(host):
    return hashlib.sha256(Path(host).read_bytes()).hexdigest()


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Reserved guest required")
    extras()
