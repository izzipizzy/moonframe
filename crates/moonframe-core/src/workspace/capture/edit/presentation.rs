use crate::{CaptureError, Node};

#[derive(Default, PartialEq)]
pub(super) struct Changes {
    pub(super) texts: usize,
    pub(super) layout: usize,
    pub(super) styles: usize,
}

pub(super) fn check(
    baseline: &mut Node,
    candidate: &Node,
    presentation: bool,
    allow_unchanged: bool,
) -> Result<Changes, CaptureError> {
    let mut changes = Changes::default();
    changes.copy_allowed(baseline, candidate, presentation);
    // Compare the entire tree even during recovery. Only the requirement
    // for a visible difference can lapse when the owner has drawn again.
    if baseline != candidate || (!allow_unchanged && changes == Changes::default()) {
        return Err(CaptureError::Unsupported);
    }
    Ok(changes)
}

impl Changes {
    // Normalize only the disposable replay. New fields stay protected by
    // Node equality without having to list them here.
    fn copy_allowed(&mut self, old: &mut Node, new: &Node, presentation: bool) {
        let (old, new) = match (old, new) {
            (Node::Text(a), Node::Text(b)) => {
                if a.text != b.text {
                    a.text.clone_from(&b.text);
                    self.texts += 1;
                }
                if presentation && (a.tone != b.tone || a.weight != b.weight) {
                    a.tone = b.tone;
                    a.weight = b.weight;
                    self.styles += 1;
                }
                return;
            },
            (Node::Stack(a), Node::Stack(b)) => {
                if presentation && a.frame.gap != b.frame.gap {
                    a.frame.gap = b.frame.gap;
                    self.layout += 1;
                }
                (&mut a.children, &b.children)
            },
            (Node::List(a), Node::List(b)) => (&mut a.rows, &b.rows),
            _ => return,
        };
        for (a, b) in old.iter_mut().zip(new) {
            self.copy_allowed(a, b, presentation);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
