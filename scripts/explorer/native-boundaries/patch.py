"""Apply or regenerate the two upstream candidates, never touch a cached checkout."""
from pathlib import Path
import difflib
import sys

base = Path(sys.argv[1]).resolve()
engine = sys.argv[2]
here = Path(__file__).resolve().parent
if engine == "gpui":
    root = base / "gpui"
    rel = "src/element.rs"
    path = root / rel
    original = path.read_text()
    start = original.index("                            node.set_bounds(accesskit::Rect {")
    stop = original.index("                            self.element.write_a11y_info", start)
    block = original[start:stop]
    changed = original[:start] + """                            // Clip the reported button, leaving layout and action dispatch alone.
                            let reported = if role == accesskit::Role::Button {
                                bounds.intersect(&window.content_mask().bounds)
                            } else {
                                bounds
                            };
""" + block.replace("(bounds.", "(reported.").replace("+ bounds.", "+ reported.") + original[stop:]
elif engine == "rune":
    root = base / "rune"
    rel = "crates/rune/src/a11y/node.rs"
    path = root / rel
    original = path.read_text()
    point = "    /// A hash of everything"
    changed = original.replace(point, """    // Scrollers update only the viewport transform. Keep their rows in content space.
    // For buttons and labels, include the ancestor clip in both the node and its fingerprint.
    fn a11y_box(&self, i: usize, role: Role, w: &Walk) -> [f32; 4] {
        let n = &self.nodes[i];
        let r = self.drawn[i];
        if !matches!(role, Role::Button | Role::Label) || w.scrolled || n.scroll.is_some() || self.launches.flying(n.id) {
            return r;
        }
        let [l, t, right, bottom] = self.screen_clip_of_parent(n.parent).map(|v| v / self.env.scale);
        let [x, y, width, height] = r;
        let (x0, y0) = (x.max(l), y.max(t));
        [x0, y0, ((x + width).min(right) - x0).max(0.0), ((y + height).min(bottom) - y0).max(0.0)]
    }

""" + point).replace("rect(self.drawn[i], ", "rect(self.a11y_box(i, role, w), ")
    assert changed.count("self.a11y_box(") == 2
else:
    raise ValueError(engine)
assert original != changed and "let reported = if role" not in original
delta = "".join(difflib.unified_diff(original.splitlines(True), changed.splitlines(True),
                                     "a/" + rel, "b/" + rel))
if "--emit" in sys.argv:
    (here / (engine + ".patch")).write_text(delta)
else:
    assert delta == (here / (engine + ".patch")).read_text()
# Test both geometry policies on the same build. Never include the switch upstream.
if "--paired" in sys.argv:
    if engine == "gpui":
        changed = changed.replace("if role == accesskit::Role::Button {", 'if role == accesskit::Role::Button && std::env::var_os("EXPECT_CLIPPED").is_some() {')
    else:
        changed = changed.replace("if !matches!(role, Role::Button | Role::Label) || w.scrolled", 'if std::env::var_os("EXPECT_CLIPPED").is_none() || !matches!(role, Role::Button | Role::Label) || w.scrolled')
path.write_text(changed)
print(delta)

