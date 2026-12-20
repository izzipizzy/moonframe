"""Inspect the actual private inputs, recording hashes without local paths."""
import hashlib
import json
from pathlib import Path
import platform
import subprocess
import sys

here = Path(__file__).resolve().parent
cache, base = map(Path, sys.argv[1:])
registry, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sources(folder):
    return {str(p.relative_to(folder)): digest(p) for p in (folder / "src").rglob("*.rs")}


args, _ = json.loads((cache / "args.json").read_text())
deps = [Path(args[i + 1].split("=", 1)[1]) for i, flag in enumerate(args) if flag == "--extern"]
deps += [p.with_suffix(".rlib") for p in deps if p.suffix == ".rmeta"]
info = dict(machine=platform.machine(), os=platform.mac_ver()[0],
            model=subprocess.check_output(["sysctl", "-n", "hw.model"], text=True).strip(),
            compiler=subprocess.check_output([args[0], "-Vv"], text=True),
            linker=digest(here.parent / "presentation/clang"),
            features=sorted(a for a in args if a.startswith("feature=")),
            dependencies={p.name: digest(p) for p in deps})
stock = sources(registry)
assert stock == sources(base / "stock/gpui")
changed = sources(base / "revised/gpui")
info["changed"] = sorted(k for k in stock.keys() | changed.keys() if stock.get(k) != changed.get(k))
assert info["changed"] == ["src/elements/div.rs", "src/elements/div/bindings.rs"]
assert changed[info["changed"][1]] == digest(here.parent / "gesture-bindings/bindings.rs")
info["div"] = [a["src/elements/div.rs"] for a in (stock, changed)]
print(json.dumps(info, sort_keys=True))
