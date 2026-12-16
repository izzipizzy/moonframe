use {
    crate::{
        Moonframe,
        e2e::{
            Natives, Registry, Root, TestAppContext, command_palette::shared, folder,
            open_with_root,
        },
    },
    gpui_kit::AppContext as _,
    serde_json::json,
};

#[gpui_kit::test]
fn pick_disabled_command(cx: &mut TestAppContext) {
    run(cx, shared::Pick::Disabled);
}

#[gpui_kit::test]
fn private_command_has_no_agent_target(cx: &mut TestAppContext) {
    run(cx, shared::Pick::Private);
}

#[gpui_kit::test]
fn missing_input_denies_capture(cx: &mut TestAppContext) {
    run(cx, shared::Pick::MissingInput);
}

fn run(cx: &mut TestAppContext, case: shared::Pick) {
    let dir = folder(shared::SHELL);
    let ws = crate::capabilities::open_for_window(dir.path(), false, None);
    let (agent, client) = case.session();
    let launch = Moonframe::new("palette").window_agent(agent);
    let mut window = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            main.update(cx, |main, cx| {
                main.install_capture(launch.capture.unwrap(), cx)
            });
            Root::new(main, window, cx)
        },
    );
    window.settle();
    window
        .app
        .update(window.cx, |app, cx| app.toggle_inspect(cx));
    window.settle();
    let label = window.cx.read_entity(&window.app, |app, _| {
        let sink = app.inspector.recorded();
        let placed = sink.borrow();
        placed
            .iter()
            .find(|node| {
                matches!(&node.crumb.block,
                    Some(crate::inspect::Pickable::Text(t)) if t==case.label()
                )
            })
            .unwrap()
            .visible
            .center()
    });
    window.click_at(label);
    case.verify("gpui", |request| {
        let before = window
            .cx
            .read_entity(&window.app, |app, _| app.inspector.frame());
        let reply = client.submit(request).unwrap();
        window.cx.run_until_parked();
        let answer = reply.try_recv().unwrap();
        assert_eq!(
            before,
            window
                .cx
                .read_entity(&window.app, |app, _| app.inspector.frame())
        );
        answer
    });
    assert_eq!(window.log(), "");
    if !matches!(case, shared::Pick::Disabled) {
        return;
    }
    window.typed("t");
    let reply = client.submit(json!({"method":"picked"})).unwrap();
    window.cx.run_until_parked();
    assert_eq!(reply.try_recv().unwrap()["error"]["code"], "stale");
}
