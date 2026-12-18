"""Stage disposable copies. Run from the repository root, outside the destination."""
from pathlib import Path
import hashlib
import shutil
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
base.mkdir()
cargo = Path.home() / ".cargo"
gp, = cargo.glob("registry/src/index.crates.io-*/gpui-0.3.0")
ru, = cargo.glob("git/checkouts/rune-*/a8ca769")
work = base / "moon"
work.mkdir()
for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
    shutil.copy(name, work)
for name in ("crates", "examples"):
    shutil.copytree(name, work / name, symlinks=True, ignore=shutil.ignore_patterns("target", ".git"))
for name in (".claude", "app", "apps", "scripts", "assets", "docs", "types", "patterns", "specs", "wit", "README.md", "conformance", "runtimes"):
    (work / name).symlink_to(Path(name).resolve())
shutil.copytree(gp, base / "gpui")
shutil.copytree(ru, base / "rune", ignore=shutil.ignore_patterns("target", ".git"))
g = base / "gpui/src"
r = base / "rune/crates/rune/src"
def edit(path, old, new):
    text = path.read_text()
    assert text.count(old) == 1, (path, old)
    path.write_text(text.replace(old, new))

# Expose the complete captured TreeUpdate only on the disposable GPUI copy.
with (g / "window/a11y/debug.rs").open("a") as f:
    f.write("""
impl crate::Window {
    /// Snapshot for the external consumer regression test.
    pub fn probe_tree(&self) -> accesskit::TreeUpdate {
        self.a11y.debug.last_tree_update.clone().expect("captured tree")
    }
}
""")
for package, v, test, expr in [
    ("moonframe", "0.38.0", "e2e", 'win.probe_tree(), sync["accesskit_id"].as_str().unwrap().parse().unwrap()'),
    ("moonframe-rune", "0.39.2", "tests", "tree.clone(), id.0"),
]:
    crate = work / "crates" / package
    # Reuse exactly the consumer already resolved for the pinned macOS adapter.
    manifest = crate / "Cargo.toml"
    deps = f'[dev-dependencies]\naccesskit_consumer = "={v}"\n'
    if "[dev-dependencies]" in manifest.read_text():
        edit(manifest, "[dev-dependencies]\n", deps)
    else:
        with manifest.open("a") as f:
            f.write("\n" + deps)
    lock = work / "Cargo.lock"
    text = lock.read_text()
    start = text.index("dependencies = [\n", text.index(f'name = "{package}"\n')) + len("dependencies = [\n")
    lock.write_text(text[:start] + f' "accesskit_consumer {v}",\n' + text[start:])
    src = crate / "src" / test / "guard_visibility.rs"
    point = '    assert_eq!(sync["click"], online);' if test == "e2e" else '        let bounds = node.bounds().unwrap();'
    code = (here / ("rune-hit.rs" if test == "tests" else "hit.rs")).read_text().replace("TREE_AND_ID", expr)
    edit(src, point, code + "\n" + point)
    if test == "tests":
        edit(src, "zip(button.rect)", "zip(if patched { button.visible } else { button.rect })")
    print(src.relative_to(work), hashlib.sha256(src.read_bytes()).hexdigest())

    # Isolate the test from a concurrently authored, unrelated mounted journey.
    journey = src.parent / "command_palette/journey.rs"
    journey.write_text(journey.read_text().replace('#[path = "mounted.rs"]\nmod mounted;\n', ""))

print("scratch", base)
