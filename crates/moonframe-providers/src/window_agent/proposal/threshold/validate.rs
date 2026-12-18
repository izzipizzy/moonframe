//! Compare complete replay trees after normalizing only the declared
//! decision and one trailing, noninteractive text cell per affected row.
use {
    crate::window_agent::proposal::threshold::Change,
    moonframe_core::{CaptureError, Node},
};

impl Change {
    pub(super) fn validate(
        &self,
        old: &mut Node,
        new: &Node,
        undo: bool,
    ) -> Result<(), CaptureError> {
        let (from, to) = self.values(undo);
        let mut rule = Rule {
            change: self,
            from,
            to,
            picked: 0,
            measured: false,
            caps: 0,
        };
        rule.visit(old, new)?;
        if rule.picked != 1 || old != new || rule.caps > usize::from(rule.measured) {
            return Err(CaptureError::Unsupported);
        }
        Ok(())
    }
}

struct Rule<'a> {
    change: &'a Change,
    from: u32,
    to: u32,
    picked: usize,
    measured: bool,
    caps: usize,
}

impl Rule<'_> {
    fn visit(&mut self, old: &mut Node, new: &Node) -> Result<(), CaptureError> {
        let picked = old.semantic_action() == Some(&self.change.target);
        let (left, right) = match (old, new) {
            (Node::Stack(a), Node::Stack(b)) => {
                if let (Some(previous), Some(next)) = (&a.extras.layout, &b.extras.layout)
                    && let Some((shown, next, measured)) = previous.threshold_transition(
                        next,
                        &self.change.feature,
                        self.from,
                        self.to,
                    )
                {
                    self.measured |= measured;
                    self.picked += usize::from(picked);
                    a.extras.layout.clone_from(&b.extras.layout);
                    if shown != next {
                        let (hidden, visible) = if next {
                            (&a.children, &b.children)
                        } else {
                            (&b.children, &a.children)
                        };
                        // An appended label also appends Luau child slots.
                        // Every existing slot must keep its original identity.
                        if !cell(hidden, visible)
                            || a.slots.len() != a.children.len()
                            || b.slots.len() != b.children.len()
                            || !a.slots.iter().zip(&b.slots).all(|(x, y)| x == y)
                        {
                            return Err(CaptureError::Unsupported);
                        }
                        a.slots.clone_from(&b.slots);
                        a.children.clone_from(&b.children);
                    }
                    return Ok(());
                }
                // A measured pane may clamp one measurement strip to this
                // threshold, before or after its rows in traversal order.
                if a.measure.is_some()
                    && a.frame.max_width == Some(self.from as f32)
                    && b.frame.max_width == Some(self.to as f32)
                {
                    self.caps += 1;
                    a.frame.max_width = b.frame.max_width;
                }
                (&mut a.children, &b.children)
            },
            (Node::Panel(a), Node::Panel(b)) => (&mut a.children, &b.children),
            (Node::List(a), Node::List(b)) => (&mut a.rows, &b.rows),
            (Node::Overlay(a), Node::Overlay(b)) => return self.visit(&mut a.content, &b.content),
            _ => return Ok(()),
        };
        for (a, b) in left.iter_mut().zip(right) {
            self.visit(a, b)?;
        }
        Ok(())
    }
}

fn label(node: &Node) -> bool {
    matches!(node, Node::Text(t) if !t.text.is_empty()
        && t.extras == Default::default() && t.reason_display.is_none())
}

fn cell(hidden: &[Node], visible: &[Node]) -> bool {
    // Either add a final label (with optional spacer), or exchange a
    // placeholder in an otherwise identical fixed slot.
    if let Some(extra) = visible.strip_prefix(hidden) {
        return matches!(extra,[text] | [Node::Spacer,text] if label(text));
    }
    let ([left @ .., a], [right @ .., b]) = (hidden, visible) else {
        return false;
    };
    if left != right {
        return false;
    }
    match (a, b) {
        (Node::Spacer, text) => label(text),
        (Node::Stack(slot), Node::Stack(filled))
            if matches!(slot.children.as_slice(), [Node::Spacer])
                && matches!(filled.children.as_slice(),[text] if label(text)) =>
        {
            let mut normalized = slot.clone();
            normalized.frame.grow = filled.frame.grow;
            normalized.children.clone_from(&filled.children);
            &normalized == filled
        },
        _ => false,
    }
}
