"""Share the original listener cases and extend their forwarding GPUI element."""
from pathlib import Path


def tests():
    here = Path(__file__).resolve().parent
    original = (here.parent / "listener-press/listener_press.rs").read_text()
    body = original.replace("    inner: Stateful<Div>,", """    inner: Stateful<Div>,
    hook: Option<BoundsHook>,""").replace("inner: target,", """inner: target,
                                hook: None,""")
    body = body.replace("        self.inner.write_a11y_info(node);", """        self.inner.write_a11y_info(node);
        if let Some(hook) = &self.hook {
            hook(node);
        }""")
    body = body.replace("    fn request_layout(", """    fn a11y_synthetic_children(
        &mut self,
        state: &mut Self::PrepaintState,
        builder: &mut gpui::A11ySubtreeBuilder,
    ) {
        Element::a11y_synthetic_children(&mut self.inner, state, builder);
    }

    fn request_layout(""")
    return body + "\n" + (here / "custom.rs").read_text()

