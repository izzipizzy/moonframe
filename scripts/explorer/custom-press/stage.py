"""Generate a clean upstream patch. Only the scratch build gets external test adapters."""
import difflib
import hashlib
from pathlib import Path
import shutil
import sys

base = Path(sys.argv[1]).resolve()
here = Path(__file__).resolve().parent
gp, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
scratch = base / "revised"
full = sys.argv[2:] == ["patch"]
if not full:
    shutil.copytree(gp, scratch, dirs_exist_ok=True)
patch = []


def emit(path, text):
    original = (gp / path).read_text() if (gp / path).exists() else ""
    patch.extend(difflib.unified_diff(original.splitlines(True), text.splitlines(True),
                                     "a/" + path if original else "/dev/null", "b/" + path))
    if not full:
        (scratch / path).write_text(text)
    print(path, hashlib.sha256(text.encode()).hexdigest())


def edit(path, changes):
    text = (gp / path).read_text()
    for old, new in changes:
        assert text.count(old) == 1, (path, old)
        text = text.replace(old, new)
    emit(path, text)


edit("src/element.rs", [
    ("let mut pushed_a11y_node = false;", "let mut click_scope = None;"),
    ("pushed_a11y_node = window.a11y.nodes.push(node_id, node);",
     """if window.a11y.nodes.push(node_id, node) {
                                click_scope = window.a11y.nodes.current_node_mut().map(|node| {
                                    window.a11y.click_targets.enter(node)
                                });
                            }"""),
    ("                            if pushed_a11y_node {", "                            if click_scope.is_some() {"),
    ("                if pushed_a11y_node {\n                    if let", "                if let Some(scope) = click_scope {\n                    if let"),
    ("                            window.a11y.node_bounds.insert(node_id, bounds);\n", ""),
    ("                        let mut builder = A11ySubtreeBuilder::new(",
     """                        let visible = bounds.intersect(&window.content_mask().bounds);
                        let scale = window.scale_factor();
                        let mut builder = A11ySubtreeBuilder::new("""),
    (".a11y_synthetic_children(&mut prepaint, &mut builder);",
     """.a11y_synthetic_children(&mut prepaint, &mut builder);
                        builder.finish_clicks(
                            visible,
                            scale,
                            scope,
                            &mut window.a11y.click_targets,
                        );"""),
])
edit("src/window/a11y.rs", [
    ("use crate::{App, Bounds, FocusId, Pixels, SharedString, Window};", "use crate::{App, FocusId, SharedString, Window};"),
    ("pub(crate) mod debug;", "pub(crate) mod debug;\npub(crate) mod press;"),
    ("node_bounds: FxHashMap<NodeId, Bounds<Pixels>>", "click_targets: press::ClickTargets"),
    ("node_bounds: FxHashMap::default()", "click_targets: press::ClickTargets::default()"),
    ("self.node_bounds.clear();", "self.click_targets.clear();"),
    ("    parent_id: NodeId,", "    parent_id: NodeId,\n    leaves_from: usize,"),
    ("            parent_id,\n            nodes,", "            parent_id,\n            leaves_from: nodes.all_nodes.len(),\n            nodes,"),
])
emit("src/window/a11y/press.rs", (here / "press.rs").read_text())
edit("src/window.rs", [
    ("        // Take listeners out temporarily so the closures can borrow Window",
     """        // Validate both dispatch paths against the current accessibility frame.
        if request.action == accesskit::Action::Click
            && self.a11y.click_targets.get(&request.target_node).is_none()
        {
            return;
        }

        // Take listeners out temporarily so the closures can borrow Window"""),
    ("""if let Some(bounds) = self.a11y.node_bounds.get(&request.target_node).copied() {
                    let center = bounds.center();""",
     """if let Some(&a11y::press::ClickTarget::Element(center)) =
                    self.a11y.click_targets.get(&request.target_node)
                {"""),
])

debug = "src/window/a11y/debug.rs"
if full:
    emit(debug, (gp / debug).read_text() + """
#[cfg(all(test, not(target_family = "wasm")))]
mod listener_press;
""")
    from cases import tests
    emit("src/window/a11y/debug/listener_press.rs", tests())
    (base / "gpui.patch").write_text("".join(patch))
else:
    shutil.copyfile(base / "gpui" / debug, scratch / debug)
