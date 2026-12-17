"""Fingerprint the exact local source inputs and their original dependency copies."""
import hashlib
from pathlib import Path
import sys

cargo = Path.home() / ".cargo"
registry, = cargo.glob("registry/src/index.crates.io-*")
rune, = cargo.glob("git/checkouts/rune-*/a8ca769")
build = Path(sys.argv[1])

def emit(name, path):
    print(hashlib.sha256(path.read_bytes()).hexdigest(), " " + name)

for base, src, names in [
    ("rune", rune, ["crates/rune/src/" + p for p in ["runtime/input/keys.rs", "window/events.rs", "a11y/node.rs"]]),
    ("mac", registry / "gpui_platform_macos-0.3.0", ["src/window.rs"]),
    ("gpui", registry / "gpui-0.3.0", ["src/element.rs"]),
]:
    for name in names:
        emit("original/" + base + "/" + name, src / name)
        emit("candidate/" + base + "/" + name, build / base / name)

for name in ["Cargo.lock", "Cargo.toml", "crates/moonframe-app/examples/window_agent.rs",
             "crates/moonframe-core/fixtures/guard-visibility.luau",
             "scripts/explorer/native-acceptance/main.luau", "scripts/explorer/native-acceptance/worker.py",
             "scripts/explorer/presentation/clang"]:
    emit(name, Path(name))
for folder in ["native-boundaries", "os-guard"]:
    for path in sorted(Path("scripts/explorer", folder).iterdir()):
        if path.is_file():
            emit(str(path), path)
