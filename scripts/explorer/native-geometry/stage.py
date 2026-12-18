"""Prepare a fresh, disposable comparison. Run from the repository root."""
from pathlib import Path
import difflib
import hashlib
import runpy
import shutil
import sys

here = Path(__file__).resolve().parent
prior = here.parent / "native-boundaries"
base = Path(sys.argv[1]).resolve()
assert not base.exists()
runpy.run_path(str(prior / "stage.py"))
consumer, = (Path.home() / ".cargo/registry/src").glob("index.crates.io-*/accesskit_consumer-0.39.2")
shutil.copytree(consumer, base / "consumer")
switch = 'std::env::var("GEOMETRY").as_deref()'
for engine, rel in [
    ("gpui", "src/element.rs"),
    ("rune", "crates/rune/src/a11y/node.rs"),
    ("consumer", "src/node.rs"),
]:
    path = base / engine / rel
    before = path.read_text()
    print(engine, "pinned", hashlib.sha256(before.encode()).hexdigest())
    if engine != "consumer":
        sys.argv = ["patch.py", str(base), engine]
        runpy.run_path(str(prior / "patch.py"))
    previous = path.read_text()
    if engine == "gpui":
        key = "window.a11y.node_bounds.insert(node_id, bounds);"
        new = """if role != accesskit::Role::Button || !reported.is_empty() {
                                window.a11y.node_bounds.insert(node_id, reported);
                            }"""
        refined = previous.replace(key, new).replace(
            "Clip the reported button, leaving layout and action dispatch alone.",
            "Use the same visible bounds for reporting and fallback clicks.")
        probe = previous.replace(key, f'if {switch} == Ok("refined") {{ {new} }} else {{ {key} }}')
        probe = probe.replace("if role == accesskit::Role::Button {", f'if {switch} != Ok("original") && role == accesskit::Role::Button {{')
        with (path.parent / "window/a11y/debug.rs").open("a") as f:
            f.write("""
impl crate::Window {
    /// Exercise the normal fallback path for a real node.
    pub fn probe_press(&mut self, id: accesskit::NodeId, cx: &mut crate::App) {
        self.handle_a11y_action(accesskit::ActionRequest {
            action: accesskit::Action::Click, target_tree: accesskit::TreeId::ROOT,
            target_node: id, data: None
        }, cx);
    }
}
""")
    elif engine == "rune":
        probe = previous.replace("if !matches!(role, Role::Button | Role::Label) || w.scrolled",
                                 f'if {switch} == Ok("original") || !matches!(role, Role::Button | Role::Label) || w.scrolled')
        refined = previous
    else:
        point = "                    if filter_result == FilterResult::Include {"
        assert previous.count(point) == 1
        refined = previous.replace(point, """                    // The point is already in the parent's local coordinate space.
                    if node.clips_children() && node.raw_bounds().is_some_and(|r| !r.contains(point)) {
                        continue;
                    }
""" + point)
        probe = refined.replace("if node.clips_children()", f'extern crate std; if {switch} == Ok("refined") && node.clips_children()')
    assert probe != previous
    path.write_text(probe)
    if refined != previous:
        patch = "".join(difflib.unified_diff(before.splitlines(True), refined.splitlines(True),
                                             "a/" + rel, "b/" + rel))
        (base / (engine + ".patch")).write_text(patch)
for package, module in [("moonframe", "e2e"), ("moonframe-rune", "tests")]:
    src = base / "moon/crates" / package / "src"
    with (src / (module + ".rs")).open("a") as f:
        f.write("\nmod geometry;\n")
sys.argv = ["affine.py", str(base)]
runpy.run_path(str(here / "affine.py"))
for patch in ("gpui.patch", "consumer.patch", "affine.patch"):
    assert (here / patch).read_bytes() == (base / patch).read_bytes(), patch

