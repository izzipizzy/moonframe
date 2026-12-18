"""Claim, stage, measure and restore one private guest session in bounded commands."""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "drain-window"))
from transfer import S, transfer

NAME = "moonframe-cast"


def machine(action, *args, limit=30):
    return subprocess.check_output([S, "machine", action, NAME, *args],
                                   timeout=limit, text=True).strip()


def guest(work):
    path = (work / "folder").read_text().strip()
    if not re.fullmatch("/tmp/mfdrain[.][a-zA-Z0-9]{8}", path):
        raise SystemExit("unexpected guest location")
    return path


def execute(work, script, limit=30):
    return machine("exec", "--timeout", str(limit), "--cwd", guest(work), "--",
                   "/bin/bash", "-ec", '[[ $(sysctl -n hw.model) == VirtualMac* ]]\n' + script,
                   limit=limit+6)


def start(work):
    if not (work / "perf.release").exists() or not (work / "live.go").exists():
        raise SystemExit("await both guest handoffs")
    if (work / "claimed").exists():
        raise SystemExit("already reserved")
    machine("claim")
    (work / "claimed").touch()
    print("claimed", flush=True)
    machine("start")
    for _ in range(20):
        try:
            machine("agent", limit=4)
            break
        except subprocess.CalledProcessError:
            time.sleep(.5)
    path = machine("exec", "--timeout", "10", "--", "/usr/bin/mktemp", "-d", "/tmp/mfdrain.XXXXXXXX")
    (work / "folder").write_text(path)
    guest(work)
    print("guest ready")


def deploy(work):
    transfer(guest(work), work / "hosts.tar", False)
    print(execute(work, """
tar xf hosts.tar
shasum -a 256 -c payload.sha256
sysctl -n hw.model
sw_vers
swiftc -O -parse-as-library marker.swift -o marker
swiftc session.swift -o session
shasum -a 256 marker session
./session save
""", 75))


def launch(work, batch):
    rounds = {"pilot": "0", "first": "1 2 3 4", "second": "5 6 7 8"}[batch]
    try:
        print(execute(work, f"""
shasum -a 256 -c payload.sha256 >/dev/null
python3 -IB run.py {batch} {rounds}
""", 135))
    finally:
        transfer(guest(work), work / (batch + ".jsonl"), True)


def finish(work):
    if (work / "folder").exists() and not (work / "clean").exists():
        path = guest(work)
        print(execute(work, """
if test -f prior; then ./session restore; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
rm -f marker session prior *.jsonl marker.swift session.swift run.py hosts.tar payload.sha256 \
    gpui-baseline gpui-candidate rune-baseline rune-candidate
rm -f app/components/{conversation-list,count-bubble,avatar}.luau app/{main,style}.luau app/mods/inbox/main.luau
if test -d app; then rmdir app/mods/inbox app/mods app/components app; fi
"""))
        machine("exec", "--timeout", "10", "--", "/bin/rmdir", path)
        (work / "clean").touch()
    if not (work / "claimed").exists():
        raise SystemExit("no claim")
    machine("suspend", limit=60)
    print("suspended", flush=True)
    machine("release")
    print("released")
    (work / "live.release").touch()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("action", choices=["start", "deploy", "pilot", "first", "second", "finish"])
    a = parser.parse_args()
    if a.action in ("pilot", "first", "second"):
        launch(a.work, a.action)
    else:
        {"start": start, "deploy": deploy, "finish": finish}[a.action](a.work)
