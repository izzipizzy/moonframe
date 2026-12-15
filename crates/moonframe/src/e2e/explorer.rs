//! Resize a real Files mount while the GPUI window stays put.
use {
    crate::e2e::{Natives, Registry, Root, TestAppContext, Window, folder, open_with_root, px},
    gpui_kit::{AppContext as _, point},
    moonframe_core::{Data, Node, SHELL, Workspace},
    std::fs,
};

const FILES: &str = "explorer#files";
const HOST: &str = r#"
return mod {
    init = function() return 241 end,
    update = function(_, width) return width end,
    view = function(width)
        return ui.row { grow = true, gap = "none",
            ui.column { class = "pane", width = width, shrink = false,
                ui.mount { "explorer", id = "files", props = { framed = true, id = "files" } },
            },
            ui.column { width = 320, ui.mount "explorer" },
        }
    end,
}
"#;

fn files() -> Data {
    let mut entries = vec![
        Data::map([("name", Data::from("src")), ("dir", Data::Bool(true))]),
        Data::map([
            ("name", Data::from("readme.md")),
            ("size", Data::Integer(0)),
        ]),
        Data::map([("name", Data::from("unknown.rs"))]),
    ];
    entries.extend((0..500).map(|i| Data::map([("name", Data::String(format!("file{i}.rs")))])));
    let main = Data::map([
        ("name", Data::from("main.rs")),
        ("size", Data::Integer(12000)),
    ]);
    Data::map([
        ("root", Data::from("sample")),
        ("path", Data::from("/sample")),
        ("available", Data::Bool(true)),
        (
            "dirs",
            Data::map([("", Data::List(entries)), ("src", Data::List(vec![main]))]),
        ),
    ])
}

fn labels(workspace: &Workspace, owner: &str) -> Vec<String> {
    let list = workspace.list(owner, "tree").unwrap();
    assert!(list.rows.len() < list.count);
    list.rows
        .iter()
        .flat_map(|row| {
            let Node::Stack(stack) = row else {
                panic!("expected a file row")
            };
            stack.children.iter().filter_map(|child| match child {
                Node::Text(text) if text.text.ends_with(" B") || text.text.ends_with(" KB") => {
                    Some(text.text.clone())
                },
                _ => None,
            })
        })
        .collect()
}

fn resize(window: &mut Window<'_>, width: i64) {
    let app = window.app.clone();
    let first = window.cx.update(|win, cx| {
        app.update(cx, |app, cx| {
            app.workspace.send(SHELL, SHELL, Data::Integer(width));
            cx.notify();
        });
        win.refresh();
        win.draw(cx).clear(cx);
        labels(&app.read(cx).workspace, FILES)
    });
    window.settle();
    assert_eq!(window.bounds("pane").size.width, px(width as f32));
    let runs = window.cx.read_entity(&app, |app, _| {
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let state = ws.slot(FILES).unwrap().state().unwrap().unwrap();
        assert_eq!(
            state.get("paneWidth").and_then(Data::as_f64),
            Some(width.min(240) as f64)
        );
        assert_eq!(state.get("selected"), Some(&Data::from("src/main.rs")));
        let settled = labels(ws, FILES);
        eprintln!("GPUI {width} first {first:?}, settled {settled:?}");
        if width >= 240 {
            assert_eq!(settled, ["12 KB", "0 B"]);
        } else {
            assert!(settled.is_empty());
        }
        assert!(labels(ws, "explorer").is_empty());
        ws.views_run()
    });
    window.settle();
    window
        .cx
        .read_entity(&app, |app, _| assert_eq!(app.workspace.views_run(), runs));
}

#[gpui_kit::test]
fn files_sizes_follow_the_allocated_pane(cx: &mut TestAppContext) {
    let dir = folder(HOST);
    let path = dir.path().join("mods/explorer");
    fs::create_dir_all(&path).unwrap();
    fs::write(
        path.join("main.luau"),
        include_str!("../../../../app/mods/explorer/main.luau"),
    )
    .unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_host("files", files());
    ws.send(FILES, FILES, Data::map([("toggle", Data::from("src"))]));
    let mut window = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        Root::new,
    );
    window.settle();
    let pane = window.bounds("pane");
    // The sidebar has another tree root below its panel title.
    window.click_at(point(pane.center().x, pane.top() + px(44.)));
    assert!(
        window
            .cx
            .update(|win, cx| window.app.read(cx).inputs.any_focused(win, cx))
    );
    let focus = window.cx.update(|win, cx| win.focused(cx).unwrap());
    window.keys("down down enter");
    for width in [239, 240, 241, 239, 241] {
        resize(&mut window, width);
        assert!(window.cx.update(|win, _| focus.is_focused(win)));
    }
    window.typed("main");
    window.cx.read_entity(&window.app, |app, _| {
        let state = app.workspace.slot(FILES).unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("query"), Some(&Data::from("main")), "{state:?}");
    });
    window.keys("escape");
    window.wheel("pane", 2400.);
    let start = window.cx.read_entity(&window.app, |app, _| {
        app.workspace.list(FILES, "tree").unwrap().start
    });
    assert!(start > 0);
    window.app.update(window.cx, |app, cx| {
        app.workspace.send(SHELL, SHELL, Data::Integer(239));
        cx.notify();
    });
    window.settle();
    window.cx.read_entity(&window.app, |app, _| {
        assert_eq!(app.workspace.list(FILES, "tree").unwrap().start, start)
    });
}
