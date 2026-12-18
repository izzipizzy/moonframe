"""Use only the perf slot. All input is inside the dedicated guest."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "reader-submit"))
import guest_submit as host


if __name__ == "__main__":
    work = Path(sys.argv[1]).resolve()
    action = sys.argv[2]
    if not (work.parent / "perf.go").exists() or (work.parent / "perf.release").exists():
        raise SystemExit("outside measurement slot")
    if action == "start":
        if (work / "claimed").exists():
            raise SystemExit("already claimed")
        host.machine("claim")
        (work / "claimed").touch()
        host.machine("start")
        host.connect(work)
    elif action == "connect":
        host.connect(work)
    elif action == "deploy":
        host.deploy(work, False)
    elif action in ("pilot","first","second"):
        host.launch(work, action)
    elif action == "finish":
        if (work / "folder").exists() and not (work / "clean").exists():
            print(host.execute(work, """
if test -f prior; then ./session restore; rm prior; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
if test -f compiled.sha256; then shasum -a 256 -c compiled.sha256; fi
rm -f gpui rune payload.sha256 Submit.m Submit.dylib compiled.sha256
"""))
        host.finish(work)
    else:
        raise SystemExit("unknown step")
