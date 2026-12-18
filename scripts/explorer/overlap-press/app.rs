mod overlap;
use gpui::{App, AppContext, Bounds, TaskExt, WindowBounds, WindowOptions, px, size};
use std::{rc::Rc, sync::mpsc};

fn main() {
    let (tx, rx) = mpsc::channel::<&'static str>();
    std::thread::spawn(move || {
        for receipt in rx {
            println!("receipt {receipt}");
        }
    });
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(416.), px(420.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|_| overlap::Layers {
                    send: Rc::new(move |name| {
                        let _ = tx.send(name);
                    }),
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
