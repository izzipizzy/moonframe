"""Generate clean deltas against native-voice, select both policies in one diagnostic build."""
import difflib
from pathlib import Path
import sys

base = Path(sys.argv[1]).resolve()
here = Path(__file__).resolve().parent
engine = sys.argv[2]
root = base / engine
switch = 'std::env::var_os("VISIBLE_PRESS_CONTROL").is_none()'
patch = []

def replace(name, changes):
    path = root / name
    old = path.read_text()
    candidate = probe = old
    for key, clean, instrumented in changes:
        assert candidate.count(key) == 1
        candidate = candidate.replace(key, clean)
        probe = probe.replace(key, instrumented)
    patch.extend(difflib.unified_diff(old.splitlines(True), candidate.splitlines(True),
                                      "a/" + name, "b/" + name))
    path.write_text(probe)

if engine == "gpui":
    previous = """if role != accesskit::Role::Button || !reported.is_empty() {
                                window.a11y.node_bounds.insert(node_id, reported);
                            }"""
    clean = """// Retain empty button bounds to guard custom click listeners too.
                            let click_bounds = if role == accesskit::Role::Button && node.is_disabled() {
                                crate::Bounds::default()
                            } else {
                                reported
                            };
                            window.a11y.node_bounds.insert(node_id, click_bounds);"""
    replace("src/element.rs", [(previous, clean, f'if {switch} {{ {clean} }} else {{ {previous} }}')])
    key = "        // Take listeners out temporarily so the closures can borrow Window"
    clean = """        // Check the last frame before either explicit dispatch or pointer fallback.
        if request.action == accesskit::Action::Click
            && self.a11y.node_bounds.get(&request.target_node).is_some_and(|r| r.is_empty())
        {
            return;
        }

""" + key
    replace("src/window.rs", [(key, clean, clean.replace("if request.action", f"if {switch} && request.action"))])
elif engine == "rune":
    import runpy
    runpy.run_path(str(here / "rune.py"), init_globals={"replace":replace, "switch":switch})
else:
    raise ValueError(engine)

out = base / (engine + ".patch")
out.write_text("".join(patch))
if (here / out.name).exists():
    assert out.read_bytes() == (here / out.name).read_bytes()
print(out.name)
