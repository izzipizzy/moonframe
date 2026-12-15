use {
    crate::tests::{click_at, folder, open, rect_of, settle, shows},
    moonframe_core::Data,
    rune::{Key, KeyEvent, Mods},
    std::fs,
};

#[test]
fn files_tab_selects_opens_and_filters_by_keyboard() {
    let dir = folder(
        r#"return mod { view=function() return ui.mount { "explorer",id="files",props={framed=true,id="files"} } end }"#,
    );
    fs::create_dir_all(dir.path().join("mods/explorer")).unwrap();
    fs::write(
        dir.path().join("mods/explorer/main.luau"),
        include_str!("../../../../app/mods/explorer/main.luau"),
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("mods/editor")).unwrap();
    fs::write(
        dir.path().join("mods/editor/main.luau"),
        include_str!("../../../../app/mods/editor/main.luau"),
    )
    .unwrap();
    let mut window = open(dir.path());
    window.update(|ui, _| {
        let file = |name: &str| {
            Data::map([
                ("name", Data::from(name)),
                ("dir", Data::Bool(false)),
                ("ignored", Data::Bool(false)),
                ("size", Data::Integer(12000)),
            ])
        };
        ui.workspace_mut().set_host(
            "files",
            Data::map([
                ("root", Data::from("sample")),
                ("path", Data::from("/sample")),
                ("available", Data::Bool(true)),
                (
                    "dirs",
                    Data::map([(
                        "",
                        Data::List(vec![file("README.md"), file("one.rs"), file("two.rs")]),
                    )]),
                ),
            ]),
        );
    });
    settle(&mut window);
    assert!(shows(&window, "12 KB"));
    let rect = rect_of(&window, |el| el.text.as_deref() == Some("README.md"));
    let [x, y, w, h] = rect;
    window.pointer_down(x + w / 2., y + h / 2.);
    window.pointer_up(x + w / 2., y + h / 2.);
    window.frame(crate::tests::FRAME);
    window.frame(crate::tests::FRAME);
    {
        let ws = window.state.workspace();
        let state = ws.slot("explorer#files").unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("selected"), Some(&Data::from("README.md")));
        assert!(ws.topic("tabs/main/open").is_none());
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    }
    click_at(&mut window, rect);
    {
        let ws = window.state.workspace();
        assert_eq!(
            ws.topic("tabs/main/open").and_then(|msg| msg.get("title")),
            Some(&Data::from("README.md")),
            "{:?}",
            ws.problems()
        );
    }
    let field = rect_of(&window, |el| el.role == "textbox");
    click_at(&mut window, field);
    for key in [Key::Text(".rs".into()), Key::Down, Key::Enter] {
        window.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        settle(&mut window);
    }
    assert!(!shows(&window, "README.md"));
    let state = window
        .state
        .workspace()
        .slot("explorer#files")
        .unwrap()
        .state()
        .unwrap()
        .unwrap();
    assert_eq!(
        state.get("selected"),
        Some(&Data::from("two.rs")),
        "{state:?}"
    );
    window.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(&mut window);
    assert!(shows(&window, "README.md"));
}

#[test]
fn an_expanding_list_has_a_viewport_inside_its_panel() {
    let dir = folder(
        r#"
        return mod {
            init = function() return 1 end,
            update = function(_, n) return n end,
            view = function(n)
                return ui.panel {title="Viewport", grow=true,
                    ui.list {id="rows", count=n, row_height=24,
                        row=function(i) return ui.text("row "..i) end}}
            end
        }
    "#,
    );
    let mut window = open(dir.path());
    for n in [10000, 1, 10000] {
        window.update(|ui, _| {
            ui.send(
                moonframe_core::SHELL,
                moonframe_core::SHELL,
                Data::Integer(n),
            )
        });
        for _ in 0..4 {
            window.frame(crate::tests::FRAME);
            window.update(|ui, tx| {
                ui.refill_lists(tx);
            });
        }
        let lists = window.state.lists.borrow();
        let list = lists.values().find(|list| list.id == "rows").unwrap();
        let height = list.seen.get().viewport[1];
        assert!(
            height > 0. && height <= 600.,
            "viewport {height}, built {:?}",
            list.window
        );
        assert!(
            list.window.len <= moonframe_core::ListWindow::FIRST.len,
            "built {:?}",
            list.window
        );
    }
}

#[test]
fn a_click_reaches_a_running_provider_before_the_next_poll() {
    use {
        moonframe_providers::{Event, Natives, Providers},
        std::{
            sync::{Arc, mpsc},
            time::Duration,
        },
    };
    let dir = folder(
        r#"return mod {
        update=function(_,msg) return nil,{{to="provider:files",msg={open=msg}}} end,
        view=function(_,app)
            local files = app.files
            local opened = files and files.dirs and files.dirs.nested
            return ui.button {if opened then "Close" else "Open",msg="nested"}
        end
    }"#,
    );
    let data = tempfile::tempdir().unwrap();
    fs::create_dir(data.path().join("nested")).unwrap();
    let path = data.path().to_owned();
    fs::create_dir_all(dir.path().join("providers/files")).unwrap();
    fs::write(
        dir.path().join("providers/files/provider.toml"),
        "kind = 'native'\npublish = 'latest'",
    )
    .unwrap();
    let mut window = open(dir.path());
    let (sender, events) = mpsc::channel();
    let (wake, ready) = mpsc::channel();
    window.state.events = Some(events);
    assert!(
        window
            .state
            .workspace_mut()
            .trace_view(moonframe_core::SHELL, true)
    );
    let mut natives = Natives::new();
    natives.insert(
        "files".into(),
        Arc::new(move || moonframe_docs::explorer::at(&path)),
    );
    window.state.providers = Some(Providers::start_with(
        dir.path().into(),
        dir.path().join("build"),
        Arc::new(move |event| {
            let published = matches!(event, Event::Newest { .. });
            let _ = sender.send(event);
            if published {
                let _ = wake.send(());
            }
        }),
        natives,
    ));
    // Wait without polling, then let the real Rune host install the result.
    let next = |window: &mut rune::Runtime<crate::Ui>, label: &str| {
        ready.recv_timeout(Duration::from_secs(4)).unwrap();
        window.update(|ui, _| assert!(ui.take_events()));
        window.frame(crate::tests::FRAME);
        assert!(shows(window, label));
        window
            .state
            .workspace()
            .slot(moonframe_core::SHELL)
            .unwrap()
            .drawn_input("files")
            .unwrap()
    };
    let startup = next(&mut window, "Open");
    assert!(startup.worker.is_some());
    assert_eq!(startup.dispatch, None);
    let [x, y, w, h] = rect_of(&window, |el| el.text.as_deref() == Some("Open"));
    window.pointer_down(x + w / 2., y + h / 2.);
    window.pointer_up(x + w / 2., y + h / 2.);
    window.frame(crate::tests::FRAME);
    assert!(!window.state.workspace().has_outgoing());
    let click = next(&mut window, "Close");
    assert_eq!(click.worker, startup.worker);
    assert!(click.dispatch.is_some());
    assert_eq!(click.revision.request, startup.revision.request + 1);

    window
        .state
        .providers
        .as_mut()
        .unwrap()
        .send_for(
            "files",
            moonframe_core::SHELL,
            7,
            Data::map([("open", Data::from(""))]),
        )
        .unwrap();
    let second = next(&mut window, "Open");
    assert_eq!(second.worker, click.worker);
    assert!(second.dispatch > click.dispatch);
    assert_eq!(second.revision.request, click.revision.request + 1);
}

#[test]
fn a_stale_wake_leaves_the_window_idle_and_only_the_winning_revision_draws() {
    use {
        moonframe_core::{SHELL, perf::ProviderRevision},
        moonframe_providers::{Handle, Publish, latest::Latest},
        std::{
            sync::{Arc, mpsc},
            time::Duration,
        },
    };
    let dir = folder(
        r#"return mod {view=function(_,app)
        return ui.list { id="results",count=1,row_height=24,
            row=function() return ui.text(app.search or "waiting") end }
    end}"#,
    );
    let mut window = open(dir.path());
    let (sender, events) = mpsc::channel();
    let handle = Handle::with_publish(
        "search",
        dir.path(),
        Data::Nil,
        Arc::new(move |event| sender.send(event).unwrap()),
        Publish::Latest,
    );
    window.state.events = Some(events);
    let (sent, ready) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let wait = Duration::from_secs(3);
    let job = Latest::start(
        "search",
        "first",
        move |text, _, _| {
            if text == "winner" {
                paused.recv_timeout(wait).unwrap();
            }
            Some(Data::from(text))
        },
        move |data, revision| {
            handle.publish_revision(data, revision);
            sent.send(()).unwrap();
        },
    )
    .unwrap();
    ready.recv_timeout(wait).unwrap();
    let before = window.state.workspace().views_run();
    job.trigger().update(|text| *text = "winner");
    assert!(!window.state.take_events());
    assert_eq!(window.state.workspace().views_run(), before);
    assert!(shows(&window, "waiting"));
    release.send(()).unwrap();
    ready.recv_timeout(wait).unwrap();
    window.update(|ui, _| assert!(ui.take_events()));
    settle(&mut window);
    assert!(shows(&window, "winner"));
    assert!(!shows(&window, "first"));
    let ws = window.state.workspace();
    assert_eq!(
        ws.host_revision("search"),
        Some(ProviderRevision {
            request: 2,
            generation: 2
        })
    );
    let tree = ws.view_tree(SHELL, &|_| true, &|_, _| None).unwrap();
    let rows = tree.nodes.iter().find_map(|n| n.list.as_deref()).unwrap();
    assert_eq!(rows.built.len, 1);
    assert_eq!(rows.count, 1);
}

const OWNER: &str = "explorer#files";

fn panes(source: &str) -> (tempfile::TempDir, rune::Runtime<crate::Ui>) {
    let dir = folder(
        r#"
        return mod {
            init = function() return 241 end,
            update = function(_, width) return width end,
            view = function(width)
                return ui.row { grow = true, gap = "none",
                    ui.column { width = width, shrink = false,
                        ui.mount { "explorer", id = "files", props = { framed = true, id = "files" } },
                    },
                    ui.column { width = 320, ui.mount "explorer" },
                }
            end,
        }
    "#,
    );
    fs::create_dir_all(dir.path().join("mods/explorer")).unwrap();
    fs::write(dir.path().join("mods/explorer/main.luau"), source).unwrap();
    let mut window = open(dir.path());
    window.update(|ui, _| {
        let mut entries = vec![
            Data::map([("name", Data::from("src")), ("dir", Data::Bool(true))]),
            Data::map([
                ("name", Data::from("readme.md")),
                ("size", Data::Integer(0)),
            ]),
            Data::map([("name", Data::from("unknown.rs"))]),
        ];
        entries
            .extend((0..500).map(|i| Data::map([("name", Data::String(format!("file{i}.rs")))])));
        let main = Data::map([
            ("name", Data::from("main.rs")),
            ("size", Data::Integer(12000)),
        ]);
        ui.workspace_mut().set_host(
            "files",
            Data::map([
                ("root", Data::from("sample")),
                ("path", Data::from("/sample")),
                ("available", Data::Bool(true)),
                (
                    "dirs",
                    Data::map([("", Data::List(entries)), ("src", Data::List(vec![main]))]),
                ),
            ]),
        );
        ui.send(OWNER, OWNER, Data::map([("toggle", Data::from("src"))]));
    });
    settle(&mut window);
    (dir, window)
}

#[test]
fn files_sizes_follow_the_allocated_pane() {
    use {crate::tests::FRAME, moonframe_core::SHELL};
    let (_dir, mut window) = panes(include_str!("../../../../app/mods/explorer/main.luau"));
    let field = rect_of(&window, |el| el.role == "textbox" && el.rect[0] < 200.);
    click_at(&mut window, field);
    for key in [Key::Down, Key::Down, Key::Enter] {
        window.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        settle(&mut window);
    }
    for width in [239, 240, 241, 239, 241] {
        window.update(|ui, _| ui.send(SHELL, SHELL, Data::Integer(width)));
        window.frame(FRAME);
        let first = shows(&window, "12 KB");
        settle(&mut window);
        // The measured strip stops at 240. The actual pane keeps growing.
        assert!(
            window.elements().iter().any(|el| {
                let [x, _, w, h] = el.rect;
                x == 0. && w == width as f32 && h > 100.
            }),
            "no full pane at {width}"
        );
        let settled = shows(&window, "12 KB");
        eprintln!("Rune {width} first {first}, settled {settled}");
        let runs = {
            let ws = window.state.workspace();
            assert!(ws.problems().is_empty(), "{:?}", ws.problems());
            let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
            assert_eq!(
                state.get("paneWidth").and_then(Data::as_f64),
                Some(width.min(240) as f64)
            );
            assert_eq!(state.get("selected"), Some(&Data::from("src/main.rs")));
            assert_eq!(settled, width >= 240);
            let sizes: Vec<_> = window
                .elements()
                .iter()
                .filter(|el| el.text.as_deref() == Some("0 B"))
                .map(|el| el.rect)
                .collect();
            assert_eq!(sizes.len(), usize::from(width >= 240));
            assert!(sizes.iter().all(|rect| rect[0] < width as f32));
            let list = ws.list(OWNER, "tree").unwrap();
            assert!(list.rows.len() < list.count);
            ws.views_run()
        };
        settle(&mut window);
        assert_eq!(window.state.workspace().views_run(), runs);
    }
    window.key(KeyEvent {
        key: Key::Down,
        mods: Mods::default(),
    });
    settle(&mut window);
    let state = window
        .state
        .workspace()
        .slot(OWNER)
        .unwrap()
        .state()
        .unwrap()
        .unwrap();
    assert_eq!(state.get("cursor"), Some(&Data::Integer(1)));
    // Deliver the keyboard reveal before taking over with the wheel.
    window.update(|ui, tx| {
        ui.refill_lists(tx);
    });
    window.frame(FRAME);
    window.wheel(100., 180., -2400.);
    for _ in 0..4 {
        window.frame(FRAME);
        window.update(|ui, tx| {
            ui.refill_lists(tx);
        });
    }
    let offset = |window: &rune::Runtime<crate::Ui>| {
        window
            .state
            .lists
            .borrow()
            .values()
            .find(|list| list.owner == OWNER)
            .unwrap()
            .seen
            .get()
            .offset[1]
    };
    let scrolled = offset(&window);
    assert!(scrolled > 0.);
    let start = window.state.workspace().list(OWNER, "tree").unwrap().start;
    assert!(start > 0);
    window.update(|ui, _| ui.send(SHELL, SHELL, Data::Integer(239)));
    settle(&mut window);
    assert_eq!(offset(&window), scrolled);
    assert_eq!(
        window.state.workspace().list(OWNER, "tree").unwrap().start,
        start
    );
}

#[test]
#[ignore = "timing experiment, optionally set MOONFRAME_EXPLORER_BASE to a previous main.luau"]
fn files_resize_cost() {
    use {crate::tests::FRAME, moonframe_core::SHELL, std::time::Instant};
    let run = |version: &str, source: &str| {
        let (_dir, mut window) = panes(source);
        assert!(shows(&window, "12 KB"));
        for (scenario, low) in [("fixed", 241), ("resize", 240), ("cross", 239)] {
            let mut samples = Vec::new();
            for i in 0..110 {
                let width = if i % 2 == 0 {
                    low
                } else {
                    241
                };
                let start = Instant::now();
                window.update(|ui, _| ui.send(SHELL, SHELL, Data::Integer(width)));
                window.frame(FRAME);
                window.frame(FRAME);
                if i >= 10 {
                    samples.push(start.elapsed());
                }
            }
            assert!(shows(&window, "12 KB"));
            for (index, duration) in samples.iter().enumerate() {
                eprintln!(
                    "sample,{version},{scenario},{index},{}",
                    duration.as_nanos()
                );
            }
            samples.sort_unstable();
            eprintln!(
                "{version} {scenario} p50 {:?} p95 {:?}",
                samples[49], samples[94]
            );
        }
    };
    if let Some(path) = std::env::var_os("MOONFRAME_EXPLORER_BASE") {
        run("baseline", &fs::read_to_string(path).unwrap());
    }
    run(
        "current",
        include_str!("../../../../app/mods/explorer/main.luau"),
    );
}
