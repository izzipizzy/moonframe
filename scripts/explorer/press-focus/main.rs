mod field;
use gpui::{
    Context, FocusHandle, IntoElement, MouseButton, Render, Role, StatefulInteractiveElement,
    Window, accesskit::Action, div, prelude::*, px, rgb,
};
use std::{collections::BTreeMap, rc::Rc};

type Sink = Rc<dyn Fn(String)>;

struct Form {
    handles: BTreeMap<&'static str, FocusHandle>,
    draft: String,
    send: Sink,
}

impl Form {
    fn new(window: &mut Window, cx: &mut Context<Self>, send: Sink) -> Self {
        let mut handles = BTreeMap::new();
        for name in [
            "Draft", "Plain", "Explicit", "OptIn", "Keep", "Parent", "Child", "Back", "Front",
            "Disabled",
        ] {
            let handle = cx.focus_handle();
            cx.on_focus(&handle, window, move |view, w, _| {
                view.emit("focus", name, w)
            })
            .detach();
            handles.insert(name, handle);
        }
        window.focus(&handles["Draft"], cx);
        Self {
            handles,
            draft: String::from("seed"),
            send,
        }
    }

    fn focused(&self, window: &Window) -> &'static str {
        self.handles
            .iter()
            .find_map(|(&name, h)| h.is_focused(window).then_some(name))
            .unwrap_or("None")
    }

    fn emit(&self, kind: &str, name: &str, window: &Window) {
        (self.send)(format!(
            "{kind} {name} {} {}",
            self.focused(window),
            self.draft
        ));
    }

    fn button(&self, name: &'static str, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let entity = cx.entity();
        div()
            .id(name)
            .role(Role::Button)
            .aria_label(name)
            .track_focus(&self.handles[name])
            .w(px(220.))
            .h(px(36.))
            .flex_shrink_0()
            .bg(rgb(0x335577))
            .focus(|s| s.bg(rgb(0x229966)))
            .on_click(cx.listener(move |view, _, w, cx| {
                if name == "OptIn" {
                    w.focus(&view.handles[name], cx);
                }
                view.emit("click", name, w);
            }))
            .when(name == "Explicit", |d| {
                d.on_a11y_action(Action::Click, move |_, w, cx| {
                    entity.read(cx).emit("listener", name, w);
                })
            })
            .when(name == "Keep", |d| {
                d.on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            })
            .when(name == "Disabled", |d| {
                d.a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
            })
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pl(px(64.))
            .pt(px(72.))
            .child(self.editor(cx))
            .child(self.button("Plain", cx))
            .child(self.button("Explicit", cx))
            .child(self.button("OptIn", cx))
            .child(self.button("Keep", cx))
            .child(
                self.button("Parent", cx).relative().child(
                    self.button("Child", cx)
                        .absolute()
                        .left(px(72.))
                        .top_0()
                        .w(px(76.))
                        .bg(rgb(0x996633)),
                ),
            )
            .child(
                div()
                    .relative()
                    .w(px(220.))
                    .h(px(36.))
                    .flex_shrink_0()
                    .child(self.button("Back", cx))
                    .child(
                        self.button("Front", cx)
                            .absolute()
                            .left(px(72.))
                            .top_0()
                            .w(px(76.))
                            .occlude()
                            .bg(rgb(0x996633)),
                    ),
            )
            .child(self.button("Disabled", cx))
    }
}

#[cfg(not(test))]
fn main() {
    use gpui::{App, Bounds, TaskExt, WindowBounds, WindowOptions, size};
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for event in rx {
            println!("receipt {event}");
        }
    });
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(400.), px(490.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                let send: Sink = Rc::new(move |event| {
                    let _ = tx.send(event);
                });
                cx.new(|cx| Form::new(window, cx, send))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests;
