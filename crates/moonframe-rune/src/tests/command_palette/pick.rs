use {
    crate::{
        Moonframe, Ui, poll,
        tests::{
            click_at,
            command_palette::{press, shared},
            folder, rect_of, settle,
        },
        view,
    },
    rune::{Env, Key, Runtime},
    serde_json::json,
    std::sync::mpsc,
};

#[test]
fn pick_disabled_command() {
    run(shared::Pick::Disabled);
}

#[test]
fn private_command_has_no_agent_target() {
    run(shared::Pick::Private);
}

#[test]
fn missing_input_denies_capture() {
    run(shared::Pick::MissingInput);
}

fn run(case: shared::Pick) {
    let dir = folder(shared::SHELL);
    let mut ui = Ui::open(dir.path().to_owned(), None);
    let (agent, client) = case.session();
    Moonframe::new("palette")
        .window_agent(agent)
        .configure_capture(&mut ui);
    let (post, wakes) = mpsc::channel();
    ui.install_agent(move |drain| post.send(drain).unwrap());
    let mut window = Runtime::new(ui, view, (800., 600.), Env::new(true, 1.));
    window.poll = Some(poll);
    window.on_key = Some(crate::on_key);
    settle(&mut window);
    window.update(|ui, _| ui.inspect_for(moonframe_core::SHELL));
    settle(&mut window);
    let label = rect_of(&window, |el| el.text.as_deref() == Some(case.label()));
    click_at(&mut window, label);
    case.verify("rune", |request| {
        let before = window.stats.commits;
        let reply = client.submit(request).unwrap();
        assert!(!window.update_if(wakes.try_recv().unwrap()));
        assert_eq!(before, window.stats.commits);
        reply.try_recv().unwrap()
    });
    shared::check_open(&window.state.workspace());
    if !matches!(case, shared::Pick::Disabled) {
        return;
    }
    press(&mut window, Key::Text("t".to_owned()));
    let reply = client.submit(json!({"method":"picked"})).unwrap();
    assert!(!window.update_if(wakes.try_recv().unwrap()));
    assert_eq!(reply.try_recv().unwrap()["error"]["code"], "stale");
}
