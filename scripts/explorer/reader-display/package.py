"""Freeze the exact measured inputs and prepare one disposable guest payload."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observer import observer
from stage import HERE, ROOT, MODULE, DRIVER, FIELDS, probe, OLD

RAW = HERE.parent / "raw/reader-display"
BINS = ["gpui", "rune"]
APP = ["app/style.luau"] + [f"app/components/{c}.luau" for c in (
    "conversation-list", "avatar", "count-bubble")]
SCRIPT = ["session.swift", "run.py"]
MARKER = "scripts/explorer/presentation/marker.swift"
SOURCES = [MODULE, DRIVER, "Cargo.lock", "Cargo.toml", "crates/moonframe-app/Cargo.toml",
           "crates/moonframe-core/Cargo.toml", "crates/moonframe-core/src/node/read.rs",
           "scripts/explorer/presentation/clang"]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def package(work, directory):
    sources = {k: (ROOT / k).read_text() for k in SOURCES}
    import runpy
    old = runpy.run_path(str(OLD / "stage.py"))
    driver = old["driver"]
    prior = json.loads(gzip.decompress((HERE.parent / "raw/reader-paired/sources.json.gz").read_bytes()))
    for prefix in ["baseline/", "candidate/", "prepared/"]:
        sources[prefix + FIELDS] = prior[prefix + FIELDS]
    assert sources["prepared/" + FIELDS] == (work / "project" / FIELDS).read_text()
    for name in APP:
        assert prior[name] == sources.setdefault(name, (ROOT / name).read_text())
    assert (OLD / "main.luau").read_text() == prior["scripts/explorer/reader-hosts/main.luau"]
    for key, fn in [(MODULE, probe), (DRIVER, driver)]:
        sources["clock/" + key] = (work / "project" / key).read_text()
        assert fn(sources[key]) == sources["clock/" + key]
    payload = {name: (ROOT / name).read_bytes() for name in APP}
    payload.update({name: ((HERE if name == "run.py" else OLD) / name).read_bytes() for name in SCRIPT})
    sources[MARKER] = (ROOT / MARKER).read_text()
    payload["marker.swift"] = observer(sources[MARKER]).encode()
    payload["app/main.luau"] = b'return mod { view = function() return ui.mount "inbox" end }\n'
    payload["app/mods/inbox/main.luau"] = (OLD / "main.luau").read_bytes()
    dest = work / "payload"
    dest.mkdir()
    for name, body in payload.items():
        path = dest / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(body)
        sources["payload/" + name] = body.decode()
    with (directory / "sources.json.gz").open("xb") as out:
        out.write(gzip.compress(json.dumps(sources).encode(), mtime=0))
    manifest = {name: sha(body) for name, body in payload.items()}
    manifest.update({name: sha((work / name).read_bytes()) for name in BINS})
    contents = "".join(f"{h}  {k}\n" for k, h in sorted(manifest.items()))
    with (directory / "payload.sha256").open("x") as out:
        out.write(contents)
    (dest / "payload.sha256").write_text(contents)
    with tarfile.open(work / "hosts.tar", "x") as tar:
        for name in [*manifest, "payload.sha256"]:
            tar.add((work if name in BINS else dest) / name, arcname=name)
    print("payload", len(manifest), "files", sha((work / "hosts.tar").read_bytes()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--directory", type=Path, default=RAW)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    package(args.work, args.directory)
