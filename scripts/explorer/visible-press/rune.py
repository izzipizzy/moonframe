"""Generate the Rune press-only delta against the geometry build."""
key = "    Step(i32),"
variant = """    /// Never turn a request made while hidden into a later press.
    Press { id: NodeId, visible: bool },
""" + key

old = "Action::Press(path, crate::PointerButton::Primary)"
press = "Action::A11y(path, A11yAct::Press { id, visible: self.a11y_press_visible(i) })"
guard = "        let action = match (request.action, link) {"
check = """        if pressable && matches!(request.action, Ak::Click | Ak::Expand | Ak::Collapse)
            && (n.a11y.disabled || n.a11y.hidden)
        {
            return false;
        }
""" + guard
instrumented = f"if {switch} {{ {press} }} else {{ {old} }}"
click = "(Ak::Click, None) if pressable => " + old
expand = "                " + old + "\n            }"

marker = "    /// Runs a queued accessibility action in its frame."
geometry = """    /// Require a point in the drawn intersection that also passes the pointer's
    /// local clip test. A rotated bounding box alone can overlap a clipped row.
    pub(super) fn a11y_press_visible(&self, i: usize) -> bool {
        let Some(&[x, y, w, h]) = self.drawn.get(i) else { return false };
        let [l, t, r, b] = self.screen_clip_of_parent(self.nodes[i].parent).map(|v| v / self.env.scale);
        let (x0, y0) = (x.max(l).max(0.0), y.max(t).max(0.0));
        let (x1, y1) = ((x + w).min(r).min(self.viewport.0), (y + h).min(b).min(self.viewport.1));
        x0 < x1 && y0 < y1 && self.node_contains(i, (x0 + x1) * 0.5, (y0 + y1) * 0.5)
    }

""" + marker
start = "            A11yAct::Focus(link) => {"
dispatch = """            // Only the normal action dispatcher can authorize an accessibility press.
            A11yAct::Press { .. } => false,
""" + start
replace("crates/rune/src/a11y/actions.rs", [
    (key, variant, variant),
    (guard, check, check.replace("if pressable", f"if {switch} && pressable")),
    (click, click.replace(old, press), click.replace(old, instrumented)),
    (expand, expand.replace(old, press), expand.replace(old, instrumented)),
    (marker, geometry, geometry),
    (start, dispatch, dispatch),
])

entry = "    pub(super) fn run_action(&mut self, action: Action, tx: &mut Tx) -> bool {"
normalize = entry + """
        // Revalidate the exact node before timing or dispatch. Visible requests
        // use the existing press path, including its logging and live-only Tx.
        let action = match action {
            Action::A11y(path, A11yAct::Press { id, visible }) => {
                let Some(&i) = self.node_index.get(&id) else { return false };
                let n = &self.nodes[i];
                if n.path != path || n.a11y.disabled || n.a11y.hidden || !self.allowed(i)
                    || self.subtree_exiting(i) || self.subtree_unmounted(i)
                    || !self.inh_scratch.get(i).is_some_and(|h| h.opacity > 0.0)
                    || n.handlers.on_press.is_none()
                {
                    return false;
                }
                if visible && self.a11y_press_visible(i) {
                    Action::Press(path, crate::PointerButton::Primary)
                } else {
                    Action::A11y(path, A11yAct::ScrollIntoView)
                }
            }
            other => other,
        };"""
replace("crates/rune/src/runtime/input/action.rs", [(entry, normalize, normalize)])

