"""Tie each build to the full source tree checked in the upstream suite."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
kit = here.parent
work, cache = (Path(p).resolve() for p in sys.argv[1:])
staged = work / "scripts/explorer"
live = work / "live"
dense = work / "dense"
registry, = Path.home().glob(".cargo/registry/src/index.crates.io-*/gpui-0.3.0")
reference = kit / "raw/binding-suite/inputs.json"
suite = json.loads(reference.read_text())


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def tree(folder):
    paths = {str(p.relative_to(folder)): digest(p) for p in folder.rglob("*")
             if p.is_file() and p.name != ".cargo-ok" and "__pycache__" not in p.parts}
    return hashlib.sha256(json.dumps(paths, sort_keys=True).encode()).hexdigest()


def run(script, *args):
    return subprocess.check_output([sys.executable, "-IB", script, *args], text=True)


patch = kit / "binding-suite/gpui.patch"
assert digest(patch) == suite["kit"]["binding-suite/gpui.patch"]
trees = {"stock": tree(registry), "revised": tree(live / "revised-gpui")}
assert trees == {"stock": suite["trees"]["archive"], "revised": suite["trees"]["fixed"]}
for arm in trees:
    assert tree(dense / arm / "gpui") == trees[arm]
    assert digest(live / arm) == digest(live / "payload" / arm)
for file, expected in suite["cache"].items():
    assert digest(cache / file) == expected
with tempfile.TemporaryDirectory(dir=work) as tmp:
    fresh = Path(tmp)
    run(here / "prepare.py", fresh)
    for study in ("binding-cost", "binding-window"):
        assert tree(fresh / "scripts/explorer" / study) == tree(staged / study)
    run(fresh / "scripts/explorer/binding-window/stage.py", fresh / "live")
    assert tree(fresh / "live/revised-gpui") == trees["revised"]
    host = "project/crates/moonframe"
    assert tree(fresh / "live" / host) == tree(live / host)
    run(fresh / "scripts/explorer/binding-window/guest.py", fresh / "live", "--source-only")
    assert digest(fresh / "live/payload/main.swift") == digest(live / "payload/main.swift")
sources = [reference, patch, kit / "reader-hosts/session.swift", kit / "reader-hosts/guest.py", kit / "presentation/clang", here / "prepare.py", here / "proof.py"]
for study in ("binding-cost", "binding-window"):
    sources.extend(p for p in (kit / study).iterdir() if p.is_file())
assert digest(staged / "binding-cost/dense.rs") == digest(kit / "binding-cost/dense.rs")
assert digest(live / "payload/app/main.luau") == digest(kit / "binding-window/main.luau")
assert digest(live / "payload/run.py") == digest(staged / "binding-window/run.py")
print(json.dumps({
    "trees": trees, "host": tree(live / "project/crates/moonframe"),
    "inputs": {str(p.relative_to(kit)): digest(p) for p in sources},
    "cache": suite["cache"],
    "staged": {name: tree(staged / name) for name in ("binding-cost", "binding-window")},
    "transfer": digest(live / "send.py"),
    "guest": [json.loads(line) for line in run(staged / "binding-window/proof.py", live).splitlines()],
    "dense": json.loads(run(staged / "binding-cost/proof.py", cache, dense)),
}, sort_keys=True, indent=2))
