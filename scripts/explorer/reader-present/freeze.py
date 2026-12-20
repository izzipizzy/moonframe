"""Collect fixed-scope stage logs and the operator's validated JSONL. Never replace evidence."""
from pathlib import Path
import re
import sys

sys.path.insert(0,str(Path(__file__).resolve().parent))
from prepare import HERE, RAW, sha


def add(path,data):
    if path.is_file() and path.read_bytes() == data:
        return
    with path.open("xb") as target:
        target.write(data)


def sanitize(work,text):
    for path in (work.resolve(),work):
        text = text.replace(str(path),"<work>")
    text = text.replace(str(HERE.parents[2]),"<repo>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    text = re.sub(r"/tmp/mfdrain[.][a-zA-Z0-9]+", "<guest>", text)
    text = re.sub(r"https?://[^\s'\"]+", "<transfer>", text)
    assert not re.search(r"/Users/|/var/folders/|/tmp/mf-",text)
    return text


def collect(work):
    for path in sorted(work.glob("*.log")):
        if path.name.startswith("seal-"):
            continue
        label = "first-"+path.name if path.name.startswith("guest-") else path.name
        add(RAW/label,sanitize(work,path.read_text()).encode())
    add(RAW/"first-pilot.jsonl",(work/"pilot.jsonl").read_bytes())
    retry = work.parent/"live2"
    for path in sorted(retry.glob("guest-*.log")):
        add(RAW/path.name,sanitize(retry,path.read_text()).encode())
    for part in ("pilot","paired"):
        if (retry/(part+".jsonl")).is_file():
            data = (retry/(part+".jsonl")).read_bytes()
            assert data == sanitize(work,data.decode()).encode()
            add(RAW/(part+".jsonl"),data)
    add(RAW/"payload.sha256",(retry/"package/manifest").read_bytes())
    for source,dest in [("package/Probe.m","Probe.m"),("package/manifest","first-payload.sha256"),
                        ("preformat/package/manifest","initial.sha256"),("detached.trace","detached.trace")]:
        add(RAW/dest,(work/source).read_bytes())
    related = ["reader-hardware/Probe.m","reader-submit/guest_submit.py","reader-hosts/guest.py",
               "drain-window/transfer.py","raw/reader-submit/payload.sha256",
               "raw/reader-hardware/reader-submit-first.jsonl.gz"]
    table = "".join(f"{sha(HERE.parent/name)}  {name}\n" for name in related)
    add(RAW/"prior.sha256",table.encode())


def seal():
    for path in RAW.iterdir():
        assert not re.search(rb"/Users/|/var/folders/|/tmp/mf-",path.read_bytes())
    names = sorted(p for p in HERE.iterdir() if p.is_file())
    add(RAW/"scripts.sha256","".join(f"{sha(p)}  {p.name}\n" for p in names).encode())
    files = sorted(RAW.iterdir())
    add(RAW/"SHA256SUMS","".join(f"{sha(p)}  {p.name}\n" for p in files).encode())
    print("sealed",len(files),"files")


if __name__=="__main__":
    if not __debug__ or (RAW/"SHA256SUMS").exists():
        raise SystemExit("enable assertions and use an unsealed directory")
    if sys.argv[1]=="seal":
        seal()
    else:
        collect(Path(sys.argv[1]))
