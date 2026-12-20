"""Transfer the synthetic logging comparison, preserving complete guest receipts."""
from pathlib import Path
import sys

KIT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(KIT / "reader-submit"))
from guest_submit import connect, execute, guest, machine, transfer


def deploy(work):
    transfer(guest(work), work / "probes.tar", False)
    print(execute(work, """
set -o pipefail
tar -xf probes.tar
shasum -a 256 -c payload.sha256
python3 -B cursor.py save
(sw_vers; sysctl -n hw.model hw.ncpu hw.memsize; swiftc --version; python3 --version; bash guest.sh) |tee guest.txt
""", 120))


def collect(work):
    print(execute(work, (KIT / "drain-arrival/collect.sh").read_text()))
    transfer(guest(work), work / "results.tgz", True)


def finish(work):
    if not (work / "claimed").exists():
        raise ValueError("no lease")
    if (work / "folder").exists() and not (work / "clean").exists():
        path = guest(work)
        print(execute(work, """
if test -f cursor; then python3 -B cursor.py restore; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
"""))
        machine("exec", "--timeout", "15", "--", "/bin/rm", "-rf", path)
        (work / "clean").touch()
    machine("suspend", limit=60)
    print("suspended")
    machine("release")
    print("released")


def start(work):
    if (work / "claimed").exists():
        raise ValueError("already claimed")
    machine("claim")
    (work / "claimed").touch()
    machine("start")
    connect(work)


if __name__ == "__main__":
    actions = dict(start=start, connect=connect, deploy=deploy, collect=collect, finish=finish)
    actions[sys.argv[2]](Path(sys.argv[1]))
