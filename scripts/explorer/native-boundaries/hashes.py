"""Identify both the pinned inputs and the exact staged test sources."""
from hashlib import sha256
from pathlib import Path
import sys

base = Path(sys.argv[1]).resolve()
cargo = Path.home() / ".cargo"
reg, = cargo.glob("registry/src/index.crates.io-*")
ru, = cargo.glob("git/checkouts/rune-*/a8ca769")
kit, = cargo.glob("git/checkouts/gpui-kit-*/8ee238f")

def digest(root, name, label):
    print(sha256((root / name).read_bytes()).hexdigest(), f" {label}/{name}")

for name in ("Cargo.lock", "crates/moonframe-core/fixtures/guard-visibility.luau",
             "crates/moonframe/src/e2e/guard_visibility.rs", "crates/moonframe-rune/src/tests/guard_visibility.rs"):
    digest(Path.cwd(), name, "input")
for name in ("gpui-0.3.0/src/element.rs", "gpui_platform_macos-0.3.0/src/window.rs",
             "winit-0.30.13/src/platform_impl/macos/view.rs",
             "accesskit_consumer-0.38.0/src/node.rs", "accesskit_consumer-0.39.2/src/node.rs",
             "accesskit_macos-0.26.3/src/adapter.rs", "accesskit_macos-0.27.2/src/adapter.rs"):
    digest(reg, name, "registry")
for name in ("src/a11y/node.rs", "src/a11y/tree.rs", "src/runtime/input/keys.rs",
             "src/runtime/input/hit.rs", "src/window/events.rs", "src/edit/input.rs"):
    digest(ru / "crates/rune", name, "rune-a8ca769")
digest(kit, "crates/base/src/input/base/state.rs", "gpui-kit-8ee238f")
for name in ("gpui/src/element.rs", "gpui/src/window/a11y/debug.rs", "gpui/src/window.rs",
             "rune/crates/rune/src/a11y/node.rs", "rune/crates/rune/src/runtime/input/keys.rs",
             "moon/Cargo.lock", "moon/crates/moonframe/Cargo.toml", "moon/crates/moonframe-rune/Cargo.toml",
             "moon/crates/moonframe/src/e2e/guard_visibility.rs", "moon/crates/moonframe-rune/src/tests/guard_visibility.rs"):
    digest(base, name, "scratch")

