"""Record just source identities and boolean evidence, never local paths."""
import hashlib
import json
import mmap
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
root = here.parents[2]
base = Path(sys.argv[1]).resolve()
project = base / "project"
stock, = (Path.home()/".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
patched = base / "gpui"


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def sources(gp):
    return {str(p.relative_to(gp)): digest(p) for p in (gp / "src").rglob("*.rs")}


a, b = sources(stock), sources(patched)
changed = sorted(p for p in a.keys() | b.keys() if a.get(p) != b.get(p))
assert changed == ["src/elements/div.rs", "src/elements/div/lifecycle.rs"]
assert digest(project / "Cargo.lock") == digest(root / "Cargo.lock")
print(json.dumps(dict(changed=changed, stock=a[changed[0]], patched=b[changed[0]],
                      lock=digest(root/"Cargo.lock"),
                      patch=digest(here.parent / "focus-policy/gpui.patch"))))
for name in ("src/render/elements.rs", "src/e2e/interrupt.rs", "src/e2e/main.luau",
             "src/app.rs", "examples/gesture.rs", "src/gesture_pipe.rs"):
    file = project/"crates/moonframe"/name
    print(json.dumps(dict(file=name, sha256=digest(file))))
for arm in ("stock", "patched"):
    for suffix in ("", "-tests"):
        exe = base / (arm + suffix)
        with exe.open("rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
            print(json.dumps(dict(file=exe.name, sha256=hashlib.sha256(data).hexdigest(),
                registry_source=data.find(b"gpui-0.3.0/src/elements/div.rs") >= 0,
                patched_source=data.find(b"/gpui/src/elements/div.rs") >= 0)))
