//! Names for controls in the accessibility tree, including icon-only buttons
//! and declared rows that currently have no click action.

use {
    gpui_kit::{component::button::Button as GpuiButton, *},
    moonframe_core::{Button, Item, Stack},
};

/// A `ui.button` named by [`Button::accessible_name`] where that is not
/// its label, as an icon-only one is named by its tooltip, else its icon.
pub(super) fn button(element: GpuiButton, button: &Button) -> GpuiButton {
    let name = button.accessible_name();
    if name.is_empty() || name == button.label {
        element
    } else {
        element.accessibility_label(name)
    }
}

/// Keep a declared row named while disabled. GPUI advertises Click only
/// when the renderer attaches a click listener.
pub(super) fn stack<E: StatefulInteractiveElement>(element: E, stack: &Stack) -> E {
    if stack.clickable() || stack.extras.declaration.is_some() {
        named_button(element, stack.accessible_name())
    } else {
        element
    }
}

/// An item that takes a click, as a button named by its label.
pub(super) fn item<E: StatefulInteractiveElement>(element: E, item: &Item) -> E {
    if item.action.is_some() || item.extras.copy.is_some() {
        named_button(element, item.accessible_name())
    } else {
        element
    }
}

fn named_button<E: StatefulInteractiveElement>(element: E, name: String) -> E {
    let element = element.role(Role::Button);
    if name.is_empty() {
        element
    } else {
        element.aria_label(name)
    }
}
