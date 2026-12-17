"""Optional operator-side validation on the coordinator's exclusive test guest."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/"reader-submit"))
from guest_submit import start, connect, finish, guest, transfer, execute


def main(work, action):
    if action == "finish":
        if (work/"folder").exists() and not (work/"clean").exists():
            print(execute(work, """
if test -f prior; then ./session restore; rm prior; fi
if test -f manifest; then shasum -a 256 -c manifest; fi
if test -f compiled; then shasum -a 256 -c compiled; fi
rm -f gpui rune manifest Probe.m Probe.dylib compiled trial.tar build.sh
rm -f app/providers/pulse/{provider.toml,pulse.py}
if test -d app/providers/pulse; then rmdir app/providers/pulse app/providers; fi
"""))
        finish(work)
        (work.parent/(work.name+".release")).touch()
        return
    if not (work.parent/"native.release").exists() or not (work.parent/"live.go").exists():
        raise SystemExit("wait for the coordinator's exclusive guest slot")
    if action == "start":
        start(work)
    elif action == "connect":
        connect(work)
    elif action == "deploy":
        transfer(guest(work),work/"trial.tar",False)
        print(execute(work,"""
tar xf trial.tar
sysctl -n hw.model
sw_vers
bash build.sh
swiftc session.swift -o session
./session save
""",75))
    elif action in ("pilot","paired"):
        try:
            print(execute(work,"python3 -IB run.py "+action+" --validation-guest",80))
        finally:
            transfer(guest(work),work/(action+".jsonl"),True)
    else:
        raise SystemExit("unknown action")


if __name__ == "__main__":
    main(Path(sys.argv[1]),sys.argv[2])
