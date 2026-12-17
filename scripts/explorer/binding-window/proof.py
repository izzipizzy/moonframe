"""Record source, patch and binary identities without local paths."""
import hashlib
import json
import mmap
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
root = here.parents[2]
base = Path(sys.argv[1]).resolve()
project = base / "project"
stock, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
div = "src/elements/div.rs"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sources(folder):
    return {str(p.relative_to(folder)): digest(p) for p in (folder / "src").rglob("*.rs")}


assert digest(project / "Cargo.lock") == digest(root / "Cargo.lock")
original = sources(stock)
for name in ("src/render/elements.rs", "src/app.rs", "examples/gesture.rs",
             "src/gesture_pipe.rs"):
    path = project / "crates/moonframe" / name
    print(json.dumps(dict(file=name, sha256=digest(path))))
for name in ("button-interrupt/stage.py", "button-interrupt/pipe.rs", "button-interrupt/example.rs",
             "os-guard/main.swift", "press-focus/driver.swift", "native-voice/transfer.py",
             "presentation/clang"):
    print(json.dumps(dict(file=name, sha256=digest(here.parent / name))))
for name in ("Cargo.lock", "crates/moonframe/src/render/elements.rs"):
    print(json.dumps(dict(file=name, sha256=digest(root / name))))
specs = {
    "stock": (stock, None, None),
    "prior": (base / "gpui", "focus-policy", "lifecycle"),
    "revised": (base / "revised-gpui", "gesture-bindings", "bindings"),
}
for arm, (folder, study, test) in specs.items():
    changed = sources(folder)
    diff = sorted(k for k in original.keys() | changed.keys() if original.get(k) != changed.get(k))
    assert diff == ([div, f"src/elements/div/{test}.rs"] if test else [])
    patch = digest(here.parent / study / "gpui.patch") if study else None
    with (base / arm).open("rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        markers = [key for key, (src, _, _) in specs.items()
                   if data.find(f"/{src.name}/{div}".encode()) >= 0]
        print(json.dumps(dict(arm=arm, sha256=hashlib.sha256(data).hexdigest(),
                              markers=markers, patch=patch, div=changed[div], changed=diff)))
        assert markers == [arm]
