"""Experimental incremental Rune diff on top of native-boundaries/rune.patch."""
import difflib
from pathlib import Path
import sys

base = Path(sys.argv[1]).resolve()
root = base / "rune"
rel = "crates/rune/src/a11y/"
control = 'std::env::var("GEOMETRY").as_deref() == Ok("original") || '
experiment = 'if std::env::var("GEOMETRY").as_deref() != Ok("affine") { return None; }'
delta = []

def amend(file, replacements):
    path = root / (rel + file)
    old = path.read_text()
    new = old
    for a, b in replacements:
        assert new.count(a) == 1, a
        new = new.replace(a, b)
    path.write_text(new)
    delta.extend(difflib.unified_diff(old.replace(control, "").splitlines(True),
                                    new.replace(control, "").replace("        " + experiment + "\n", "").splitlines(True),
                                    "a/" + rel + file, "b/" + rel + file))

amend("tree.rs", [
    ("    pub(super) shift: [f32; 2],", """    pub(super) shift: [f32; 2],
    /// Turn of the nearest emitted ancestor. Intermediate layout groups can be absent.
    pub(super) parent_turn: u32,"""),
    ("shift: up.shift, scrolled: up.scrolled", "shift: up.shift, scrolled: up.scrolled, parent_turn: up.parent_turn"),
    ("                w.slot = slots.len() - 1;", """                w.slot = slots.len() - 1;
                w.parent_turn = self.inh_scratch.get(i).map_or(0, |h| h.turn);"""),
])
helper = """    // Keep turned geometry in its upright content space. Offset, unlike position,
    // is a vector, so only the inverse linear part acts on the accumulated scroll.
    fn a11y_turned(&self, i: usize, w: &Walk) -> Option<(accesskit::Rect, Affine)> {
        EXPERIMENT
        let turn = self.turn_of(i)?;
        let [x, y, right, bottom] = self.unturned_drawn.get(i)?.0;
        let basis = |[a, b, c, d, tx, ty]: [f32; 6]| {
            Affine::new([a, c, b, d, tx / self.env.scale, ty / self.env.scale].map(f64::from))
        };
        let [a, b, c, d, _, _] = turn.mat;
        let n = &self.nodes[i];
        let [dx, dy] = self.scrolls.get(&n.id).filter(|_| n.scroll.is_some())
            .map_or([0.0; 2], |s| self.content_to_window(i, s.drawn));
        let [sx, sy] = [w.shift[0] + dx, w.shift[1] + dy];
        let local = [a * sx + c * sy, b * sx + d * sy];
        let bounds = rect([x, y, right - x, bottom - y], local);
        let parent = w.parent_turn.checked_sub(1).and_then(|k| self.turn_scratch.get(k as usize))
            .map_or(Affine::IDENTITY, |p| basis(p.mat));
        let scroll = Affine::translate((-f64::from(dx), -f64::from(dy)));
        Some((bounds, parent.inverse() * scroll * basis(turn.mat)))
    }

""".replace("EXPERIMENT", experiment)
amend("node.rs", [
    ("    /// A hash of everything", helper + "    /// A hash of everything"),
    ("        let r = rect(self.a11y_box(i, role, w), w.shift);", """        let r = if let Some((bounds, transform)) = self.a11y_turned(i, w) {
            transform.as_coeffs().map(f64::to_bits).hash(&mut h);
            bounds
        } else {
            rect(self.a11y_box(i, role, w), w.shift)
        };"""),
    ("        node.set_bounds(rect(self.a11y_box(i, role, w), shift));", """        if let Some((bounds, transform)) = self.a11y_turned(i, w) {
            node.set_transform(transform);
            node.set_bounds(bounds);
        } else {
            node.set_bounds(rect(self.a11y_box(i, role, w), shift));
        }"""),
])
(base / "affine.patch").write_text("".join(delta))
consumer = base / "consumer/src/node.rs"
s = consumer.read_text()
assert s.count('== Ok("refined")') == 1
consumer.write_text(s.replace('std::env::var("GEOMETRY").as_deref() == Ok("refined")',
                              'matches!(std::env::var("GEOMETRY").as_deref(), Ok("refined" | "affine"))'))
