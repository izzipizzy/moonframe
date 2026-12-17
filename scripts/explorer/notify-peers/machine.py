"""Claim the dedicated guest once, keep the session private and restore it on finish."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent/"reader-submit"))
import guest_submit as host


def run(work, step):
    if not (work.parent/"control.release").exists() or (work.parent/"perf.release").exists():
        raise SystemExit("outside guest slot")
    if step == "start":
        if (work/"claimed").exists():
            raise SystemExit("already reserved")
        host.machine("claim")
        (work/"claimed").touch()
        host.machine("start")
        host.connect(work)
    elif step == "connect":
        host.connect(work)
    elif step == "deploy":
        host.transfer(host.guest(work),work/"probes.tar",False)
        print(host.execute(work,"""
tar -xf probes.tar
shasum -a 256 -c payload.sha256
sw_vers
sysctl -n hw.model hw.ncpu hw.memsize
clang --version|head -1
swiftc --version
python3 --version
clang -fobjc-arc -Wall -Wextra -Werror -O2 -dynamiclib -framework Metal -framework QuartzCore -framework AppKit Watch.m -o Watch.dylib
swiftc -O driver.swift -o driver
swiftc session.swift -o session
shasum -a 256 driver session Watch.dylib > compiled.sha256
cat compiled.sha256
./session save
""",70))
    elif step in ("pilot","first","second"):
        try:
            print(host.execute(work,f"""
shasum -a 256 -c payload.sha256 compiled.sha256 >/dev/null
python3 -IB run.py {step}
""",130))
        finally:
            host.transfer(host.guest(work),work/(step+".jsonl"),True)
    elif step == "finish":
        if not (work/"claimed").exists():
            raise ValueError("not claimed")
        if (work/"folder").exists() and not (work/"clean").exists():
            print(host.execute(work,"""
if test -f prior; then ./session restore; fi
if test -f compiled.sha256; then shasum -a 256 -c compiled.sha256; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
"""))
            host.machine("exec","--timeout","15","--","/bin/rm","-rf",host.guest(work))
            (work/"clean").touch()
        host.machine("suspend",limit=60)
        print("suspended", flush=True)
        host.machine("release")
        (work.parent/"perf.release").touch()
        print("released")
    else:
        raise ValueError(step)


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(),sys.argv[2])
