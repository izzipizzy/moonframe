use {
    crate::input::Editor,
    gpui_kit::{base::input::InputAccessibility, *},
    moonframe_core::Input,
};

impl Editor {
    /// Keep the single focus owner and its accessible value in sync with masking.
    pub(super) fn sync_line(
        &self,
        input: &Input,
        changed: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Self::Line(state) = self else {
            return;
        };
        let mask_changed = state.read(cx).presentation().is_masked() != input.secret;
        if changed || mask_changed {
            state.update(cx, |state, cx| {
                let role = if input.secret {
                    Role::PasswordInput
                } else {
                    Role::TextInput
                };
                let label = input
                    .placeholder
                    .clone()
                    .filter(|p| !p.is_empty())
                    .map(SharedString::from);
                state.set_accessibility(
                    InputAccessibility::new(Some(role))
                        .with_label(label.clone())
                        .with_placeholder(label)
                        .with_value_exposed(!input.secret),
                );
                if mask_changed {
                    state.set_masked(input.secret, window, cx);
                }
            });
        }
    }
}
