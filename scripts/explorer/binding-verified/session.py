"""Operate only the assigned guest using an existing release signal and a private directory."""
import ipaddress
import json
from pathlib import Path
import re
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "reader-hosts"))
from guest import machine

work = Path(sys.argv[1]).resolve()
live = work / "live"
claimed = live / "claimed"
released = work.parent / "native.release"


def record(message):
    with (work / "session.log").open("a") as log:
        print(time.strftime("%H:%M:%S"), message, file=log)
    print(message, flush=True)


def folder():
    value = (live / "folder").read_text()
    if not re.fullmatch(r"/tmp/voice\.[a-zA-Z0-9]{8}", value):
        raise ValueError("unexpected private path")
    return value


def execute(script, limit=20):
    return machine("exec", "--timeout", str(limit), "--cwd", folder(), "--", "/bin/bash", "-ec",
                   '[[ $(sysctl -n hw.model) == VirtualMac* ]]\n' + script, limit=limit + 10)


def start():
    if not (work.parent / "perf.release").exists() or claimed.exists():
        sys.exit("wait for the exclusive handoff and check claim state")
    machine("claim")
    claimed.touch()
    record("moonframe-cast claimed")
    machine("start")
    record("resumed without a tab")
    for _ in range(30):
        try:
            machine("agent", limit=4)
            break
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
            record("agent handshake retry " + type(error).__name__)
            time.sleep(1)
    else:
        sys.exit("agent unavailable")
    path = machine("exec", "--timeout", "10", "--", "/usr/bin/mktemp", "-d", "/tmp/voice.XXXXXXXX")
    (live / "folder").write_text(path)
    folder()
    record("guest agent ready")


def deploy():
    peer, bridge = execute("""ipconfig getifaddr en0
route -n get default | awk '/gateway:/ {print $2}'""").splitlines()
    if not all(ipaddress.ip_address(addr).is_private for addr in (peer, bridge)):
        sys.exit("private network required")
    subprocess.run([sys.executable, "-IB", live / "send.py", live / "payload",
                    folder(), bridge, peer], check=True)
    out = execute("""shasum -a 256 -c stage.sha256
swiftc main.swift -o probe
swiftc session.swift -o restore
./restore save
shasum -a 256 probe restore""", 85)
    (work / "compile.log").write_text(out + "\n")
    record("manifest checked, probe built")


def trials():
    with (work / "guest.jsonl").open("x") as output:
        result = subprocess.run(["/Applications/Sheprd.app/Contents/MacOS/sheprd", "machine",
                                 "exec", "moonframe-cast", "--timeout", "135", "--cwd", folder(),
                                 "--", "python3", "-IB", "run.py"], stdout=output, timeout=150)
    record(f"guest runner exit {result.returncode}")
    result.check_returncode()
    rows = [json.loads(line) for line in (work / "guest.jsonl").read_text().splitlines()]
    assert [r["arm"] for r in rows] == ["stock", "revised"]
    for row in rows:
        restore, end = row["events"][-2:]
        assert row["status"] == 0 and restore["step"] == "restore" and end["step"] == "end"
        assert restore["status"] == 0 and restore["same"] and restore["keyboardSame"]
        assert not end["voiceOver"] and not row["events"][0]["voiceOver"]
        record(row["arm"] + " pointer and keyboard restored, VoiceOver off")


def finish():
    if (live / "folder").exists() and not (live / "clean").exists():
        out = execute("""if test -f prior; then ./restore; fi
if test -f stage.sha256; then shasum -a 256 -c stage.sha256; fi
if test -f probe; then shasum -a 256 probe restore; fi
rm -f stock revised app/main.luau main.swift run.py probe stage.sha256 session.swift restore prior
if test -d app; then rmdir app; fi""")
        machine("exec", "--timeout", "10", "--", "/bin/rmdir", folder())
        (live / "clean").touch()
        (work / "cleanup.log").write_text(out + "\nprivate-directory-removed\n")
    machine("suspend", limit=60)
    record("moonframe-cast suspended")
    machine("release")
    released.touch()
    record("moonframe-cast released")


action = sys.argv[2]
if released.exists() or (action != "start" and not claimed.exists()):
    sys.exit("no active session")
{"start": start, "deploy": deploy, "trials": trials, "finish": finish}[action]()
