"""Re-use the guest lifecycle, transfer checks and restoration from reader-hosts."""
from pathlib import Path
import sys
import subprocess
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "reader-hosts"))
from guest import machine, guest, transfer, finish, execute


def start(work):
    if not (work.parent / "live.go").exists():
        raise SystemExit("await live.go")
    if (work / "claimed").exists():
        raise SystemExit("already reserved")
    machine("claim")
    (work / "claimed").touch()
    print("claimed", flush=True)
    machine("start")
    connect(work)


def connect(work):
    if not (work / "claimed").exists() or (work / "folder").exists():
        raise SystemExit("expected active claim without guest folder")
    for _ in range(35):
        try:
            machine("agent", limit=4)
            break
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            time.sleep(1)
    else:
        raise SystemExit("guest agent unavailable")
    path = machine("exec", "--timeout", "10", "--", "/usr/bin/mktemp", "-d", "/tmp/mfdrain.XXXXXXXX")
    (work / "folder").write_text(path)
    guest(work)
    print("guest ready")


def deploy(work, update):
    if update:
        print(execute(work, """
shasum -a 256 -c payload.sha256 compiled.sha256
mv pilot.jsonl pilot8.jsonl
mv control.jsonl control8.jsonl
"""))
    transfer(guest(work), work / "hosts.tar", False)
    print(execute(work, """
tar xf hosts.tar
shasum -a 256 -c payload.sha256
sysctl -n hw.model
sw_vers
clang -fobjc-arc -Wall -Wextra -Werror -O2 -dynamiclib -framework Metal -framework QuartzCore -framework Foundation Submit.m -o Submit.dylib
swiftc -O -parse-as-library marker.swift -o marker
swiftc session.swift -o session
shasum -a 256 marker session Submit.dylib > compiled.sha256
cat compiled.sha256
if ! test -f prior; then ./session save; fi
""", 75))


def launch(work, batch):
    rounds = {"control": "0", "pilot": "0", "first": "1 2 3 4", "second": "5 6 7 8"}[batch]
    try:
        print(execute(work, f"""
shasum -a 256 -c payload.sha256 compiled.sha256 >/dev/null
python3 -IB run.py {batch} {rounds}
""", 135))
    finally:
        transfer(guest(work), work / (batch + ".jsonl"), True)


if __name__ == "__main__":
    work = Path(sys.argv[1])
    action = sys.argv[2]
    if action == "start":
        start(work)
    elif action == "connect":
        connect(work)
    elif action in ("deploy", "update"):
        deploy(work, action=="update")
    elif action in ("control", "pilot", "first", "second"):
        if not (work.parent / "live.go").exists():
            raise SystemExit("missing live.go")
        launch(work, action)
    elif action == "finish":
        if (work / "folder").exists() and not (work / "clean").exists():
            # Remove our two binaries only after checking the full payload.
            print(execute(work, """
if test -f prior; then ./session restore; rm prior; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
if test -f compiled.sha256; then shasum -a 256 -c compiled.sha256; fi
rm -f gpui rune payload.sha256 Submit.m Submit.dylib compiled.sha256
"""))
        finish(work)
        (work.parent / "live.release").touch()
    else:
        raise SystemExit("unexpected guest step")
