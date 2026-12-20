"""Combine the smoke, stage-only and earlier control records, retaining unsuccessful attempts."""
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from freeze import put
from report import HERE, TRIALS, sha


def repeats(work, dest):
    put(dest/"initial-repeat.sh", (work/"initial-repeat.sh").read_bytes())
    for attempt in ("repeat", "repeat-fixed"):
        source = work/attempt
        text = (work/(attempt+".log")).read_text().replace(str(HERE.parents[2]), "<repo>")
        put(dest/(attempt+".log"), text.encode())
        for label in (*TRIALS, "build-control", "build-pilot"):
            put(dest/f"{attempt}-{label}.log", (source/(label+".log")).read_bytes())
        if attempt == "repeat-fixed":
            for name in ("runs.csv","refresh.csv","drawables.csv","targets.csv"):
                put(dest/("repeat-"+name), (source/name).read_bytes())


def collect(work, dest, smoke):
    staged = (work/"staged/staged.sha256").read_bytes()
    assert (smoke/"staged.sha256").read_bytes().startswith(staged)
    for name in ("smoke-direct.log","smoke-manual.log","smoke-link.log","staged.sha256"):
        put(dest/name, (smoke/name).read_bytes())
    for name in ("runs.csv", "targets.csv", "refresh.csv", "drawables.csv"):
        put(dest/("smoke-"+name), (smoke/name).read_bytes())
    for name in ("rebuild", "inspect", "which", "build-runner", "stage", "smoke"):
        path = work/(name+".log")
        data = path.read_text().replace(str(HERE.parents[2]), "<repo>")
        data = data.replace(str(work), "<work>").replace(str(work.resolve()), "<work>")
        assert not re.search(r"/Users/|/tmp/|/var/folders/|https?://", data)
        put(dest/path.name, data.encode())
    names = ("Probe.m","Passive.m","build.sh","capture.py")
    put(dest/"runner.sha256","".join(f"{sha((HERE/n).read_bytes())}  {n}\n" for n in names).encode())


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    collect(*map(Path,sys.argv[1:]))
    repeats(Path(sys.argv[1]), Path(sys.argv[2]))
