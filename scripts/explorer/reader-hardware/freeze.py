"""Preserve the passive trials and exact historical inputs in an empty directory."""
import gzip
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, TRIALS, STUDIES, hashes, sha


def put(file, data):
    with file.open("xb") as out:
        out.write(data)


def stage(work, dest):
    dest.mkdir(exist_ok=True)
    assert not any(dest.iterdir())
    inputs = {}
    for study in STUDIES:
        previous = HERE.parent/"raw"/study
        pinned = hashes(previous/"SHA256SUMS")
        for batch in ("first","second"):
            name = batch+".jsonl"
            data = (previous/name).read_bytes()
            assert sha(data) == pinned[name]
            inputs[study+"/"+name] = pinned[name]
            put(dest/(study+"-"+name+".gz"), gzip.compress(data, mtime=0))
        if study != "reader-motion":
            data = (previous/"payload.sha256").read_bytes()
            assert sha(data) == pinned["payload.sha256"]
            name = study+"-payload.sha256"
            inputs[name] = sha(data)
            put(dest/name, data)
    for name in ("Probe-pilot.m", "Passive-pilot.m"):
        data = (work/name).read_bytes()
        inputs[name] = sha(data)
        put(dest/name, data)
    for name in ("Probe.m", "Passive.m"):
        original = Path(name).stem+"-control.m"
        data = (work/original).read_bytes()
        inputs["reader-hardware/"+name] = sha(data)
        put(dest/original, data)
    inputs["reader-hardware/build.sh"] = sha((HERE/"build.sh").read_bytes())
    for name in [*TRIALS, "controls", "build-final", "build-pilot"]:
        data = (work/(name+".log")).read_bytes()
        assert not re.search(rb"/Users/|/tmp/|/var/folders/|https?://", data)
        put(dest/(name+".log"), data)
    put(dest/"inputs.sha256", "".join(f"{v}  {k}\n" for k,v in sorted(inputs.items())).encode())


def seal(dest):
    for p in dest.glob("*.log"):
        assert not re.search(rb"/Users/|/tmp/|/var/folders/|https?://", p.read_bytes())
    lines = [f"{sha(p.read_bytes())}  {p.name}\n" for p in sorted(dest.iterdir())]
    put(dest/"SHA256SUMS", "".join(lines).encode())
    print("sealed", len(lines))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    if sys.argv[1] == "seal":
        seal(Path(sys.argv[2]))
    else:
        stage(Path(sys.argv[1]), Path(sys.argv[2]))
