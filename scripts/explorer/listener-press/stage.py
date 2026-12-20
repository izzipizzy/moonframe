"""Stage three real GPUI dispatch paths or emit the independent upstream patch."""
import difflib
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
gp, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
prior = base / "prior"
scratch = base / "gpui"
publish = sys.argv[2:] == ["patch"]
if not publish:
    shutil.copytree(gp, prior)
    shutil.copytree(gp, scratch)
    with (here.parent / "visible-press/gpui-full.patch").open() as patch:
        subprocess.run(["patch", "-p1"], cwd=prior, stdin=patch, check=True)

diff = []
def emit(path, old, new):
    diff.extend(difflib.unified_diff(old.splitlines(True), new.splitlines(True),
                                    "a/" + path if old else "/dev/null", "b/" + path))

def change(path, start, end, replacement):
    def split(root):
        text = (root / path).read_text()
        left = text.index(start)
        right = text.index(end, left)
        return text[:left], text[left:right], text[right:]
    before, stock, after = split(gp)
    previous = (prior / path).read_text()[len(before):-len(after)]
    assert before + previous + after == (prior / path).read_text()
    new = replacement(stock)
    emit(path, before + stock + after, before + new + after)
    if not publish:
        selector = ('match std::env::var("LISTENER_ARM").as_deref() {\n'
                    'Ok("stock") => { STOCK }, Ok("previous") => { PREVIOUS }, _ => { CANDIDATE }\n}'
                    .replace("STOCK", stock).replace("PREVIOUS", previous).replace("CANDIDATE", new))
        (scratch / path).write_text(before + selector + after)
    print(path, "original", digest(before + stock + after), "previous", digest(before + previous + after),
          "candidate", digest(before + new + after))

def digest(s):
    return hashlib.sha256(s.encode()).hexdigest()

def geometry(stock):
    rect = stock[:stock.index("                            self.element.write_a11y_info")]
    return """self.element.write_a11y_info(&mut node);
                            let clickable = node.supports_action(accesskit::Action::Click);
                            let reported = if clickable || role == accesskit::Role::Button {
                                bounds.intersect(&window.content_mask().bounds)
                            } else {
                                bounds
                            };
                            """ + rect.replace("bounds.", "reported.") + """                            // Only current, enabled click targets may receive a press.
                            if clickable && !node.is_disabled() && !reported.is_empty() {
                                window.a11y.node_bounds.insert(node_id, reported);
                            }
                            """

change("src/element.rs", "let scale = window.scale_factor();\n                            node.set_bounds",
       "pushed_a11y_node = window.a11y.nodes.push", geometry)
change("src/window.rs", "\n        // Take listeners out temporarily so the closures can borrow Window",
       "        if let Some(mut listeners) = self.a11y.action_listeners.remove", lambda stock: """
        // Reject stale or ineligible clicks before explicit listeners and pointer fallback.
        if request.action == accesskit::Action::Click
            && !self.a11y.node_bounds.contains_key(&request.target_node)
        {
            return;
        }
""" + stock)

debug = "src/window/a11y/debug.rs"
if publish:
    original = (gp / debug).read_text()
    emit(debug, original, original + """
#[cfg(all(test, not(target_family = "wasm")))]
mod listener_press;
""")
    emit("src/window/a11y/debug/listener_press.rs", "", (here / "listener_press.rs").read_text())
    print("patch", digest("".join(diff)))
    (base / "gpui.patch").write_text("".join(diff))
else:
    with (scratch / debug).open("a") as dest:
        dest.write("""
impl crate::Window {
    /// Read a captured tree for the standalone test runner.
    pub fn probe_tree(&self) -> accesskit::TreeUpdate {
        self.a11y.debug.last_tree_update.clone().expect("captured tree")
    }
    /// Forward to the unmodified private entry point.
    pub fn probe_action(&mut self, request: accesskit::ActionRequest, cx: &mut crate::App) {
        self.handle_a11y_action(request, cx);
    }
}
""")
    for path in ("src/element.rs", "src/window.rs", debug):
        print(path, "experiment", digest((scratch / path).read_text()))

