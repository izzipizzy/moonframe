use gpui::{Context, FocusHandle, KeyDownEvent, Role, Window, div, prelude::*, px, rgb};
use std::rc::Rc;

const NAMES: [&str; 4] = ["Before", "Target", "After", "Switch"];
struct Form {
    handles: Vec<FocusHandle>,
    enabled: bool,
    guarded: bool,
    send: Rc<dyn Fn(String)>,
}
impl Form {
    fn new(
        w: &mut Window,
        cx: &mut Context<Self>,
        guarded: bool,
        send: Rc<dyn Fn(String)>,
    ) -> Self {
        let handles: Vec<_> = NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let h = cx.focus_handle().tab_index(i as isize).tab_stop(i != 3);
                cx.on_focus(&h, w, move |view, _, _| {
                    (view.send)(format!("focus {name}"))
                })
                .detach();
                h
            })
            .collect();
        w.focus(&handles[0], cx);
        Self {
            handles,
            enabled: true,
            guarded,
            send,
        }
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.enabled = !self.enabled;
        if self.guarded {
            self.handles[1] = self.handles[1].clone().tab_stop(self.enabled);
        }
        (self.send)(format!("enabled {}", self.enabled));
        cx.notify();
    }
}
impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pl(px(60.))
            .pt(px(52.))
            .tab_group()
            .on_key_down(|ev: &KeyDownEvent, w, cx| {
                if ev.keystroke.key == "tab" {
                    if ev.keystroke.modifiers.shift {
                        w.focus_prev(cx);
                    } else {
                        w.focus_next(cx);
                    }
                    w.prevent_default();
                    cx.stop_propagation();
                }
            })
            .children(
                NAMES
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let disabled = i == 1 && !self.enabled;
                        div()
                            .id(name)
                            .track_focus(&self.handles[i])
                            .role(Role::Button)
                            .aria_label(name)
                            .w(px(200.))
                            .h(px(38.))
                            .bg(rgb(0x334455))
                            .focus(|s| s.bg(rgb(0x445566)))
                            .child(name)
                            .when(disabled, |d| {
                                d.a11y_synthetic_children(|b| b.parent_node().set_disabled())
                            })
                            .when(!self.guarded || !disabled, |d| {
                                d.on_click(cx.listener(move |view, _, _, cx| {
                                    if i == 3 {
                                        view.toggle(cx);
                                    } else {
                                        (view.send)(format!("click {name}"));
                                    }
                                }))
                            })
                    })
                    .collect::<Vec<_>>(),
            )
    }
}
#[cfg(not(test))]
fn main() {
    use gpui::{App, Bounds, TaskExt, WindowBounds, WindowOptions, size};
    let guarded = std::env::args().nth(1).as_deref() == Some("guarded");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for event in rx {
            println!("receipt {event}");
        }
    });
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(340.), px(320.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |w, cx| {
                cx.new(|cx| {
                    Form::new(
                        w,
                        cx,
                        guarded,
                        Rc::new(move |s| {
                            let _ = tx.send(s);
                        }),
                    )
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
#[cfg(test)]
mod tests;
