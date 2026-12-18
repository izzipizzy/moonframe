"""Re-use the guest lifecycle, transfer checks and restoration from reader-hosts."""
from pathlib import Path
import sys
import subprocess
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "reader-hosts"))
from guest import machine, guest, deploy, launch, finish, execute


def start(work):
    if not all((work.parent / m).exists() for m in ("native.release", "live.go")):
        raise SystemExit("await native.release and live.go")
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


if __name__ == "__main__":
    work = Path(sys.argv[1])
    action = sys.argv[2]
    if action == "start":
        start(work)
    elif action == "connect":
        connect(work)
    elif action == "deploy":
        deploy(work)
    elif action in ("pilot", "first", "second"):
        if not all((work.parent / m).exists() for m in ("native.release", "live.go")):
            raise SystemExit("missing native.release or live.go")
        launch(work, action)
    elif action == "finish":
        if (work / "folder").exists() and not (work / "clean").exists():
            # Remove our two binaries only after checking the full payload.
            print(execute(work, """
if test -f prior; then ./session restore; rm prior; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
rm -f gpui rune payload.sha256
"""))
        finish(work)
        (work.parent / "live.release").touch()
    else:
        raise SystemExit("unexpected guest step")
