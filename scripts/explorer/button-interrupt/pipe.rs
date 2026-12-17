// Inserted only into the private guest workspace.
#[cfg(not(test))]
fn gesture_updates(cx: &mut Context<MoonframeApp>) {
    use futures::StreamExt as _;
    if std::env::var("MOONFRAME_GESTURE_GUEST").as_deref() != Ok("1") {
        return;
    }
    let (tx, mut rx) = futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let msg = match line.as_str() {
                "enable" => "enable",
                "disable" => "disable",
                "redraw" => "redraw",
                _ => break,
            };
            if tx.unbounded_send(msg).is_err() {
                break;
            }
        }
    });
    cx.spawn(async move |this, cx| {
        while let Some(msg) = rx.next().await {
            if this
                .update(cx, |app, cx| {
                    app.workspace.send(SHELL, SHELL, Data::from(msg));
                    cx.notify();
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}
