//! Resize a real Files mount while the GPUI window stays put.
// keep-sorted start
#[path = "files_frame.rs"]
mod files_frame;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod review;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod vision;
// keep-sorted end

use {
    crate::e2e::{Natives, Registry, Root, TestAppContext, Window, folder, open_with_root, px},
    files_frame::{Study, Width},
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
    fn collect(node: &Node, sizes: &mut Vec<String>) {
        match node {
            Node::Stack(stack) => {
                for child in &stack.children {
                    collect(child, sizes);
                }
            },
            Node::Text(text) if text.text.ends_with(" B") || text.text.ends_with(" KB") => {
                sizes.push(text.text.clone());
            },
            _ => {},
        }
    }
    let mut sizes = Vec::new();
    for row in &list.rows {
        collect(row, &mut sizes);
    }
    sizes
}

fn observe(ws: &Workspace) -> files_frame::Observation {
    files_frame::Observation::read(
        ws,
        FILES,
        labels(ws, FILES).iter().any(|label| label == "12 KB"),
    )
}

fn check_labels(app: &crate::app::MoonframeApp, phase: &str, width: i64) {
    use crate::inspect::{Pickable, source_of};
    let sink = app.inspector.recorded();
    let nodes = sink.borrow();
    let pane = nodes
        .iter()
        .find(|p| p.crumb.label == "column.pane")
        .unwrap()
        .bounds;
    assert_eq!(pane.size.width, px(width as f32));
    let ws = &app.workspace;
    for text in ["main.rs", "12 KB", "0 B"] {
        let mut placed = nodes.iter().filter(|p| {
            matches!(&p.crumb.block, Some(Pickable::Text(t)) if t == text)
                && source_of(p, ws).0 == FILES
        });
        let label = placed.next();
        eprintln!(
            "width-first,GPUI,{phase},{width},{},{text},{:?}",
            app.inspector.frame(),
            label.map(|p| p.bounds)
        );
        assert!(placed.next().is_none());
        assert_eq!(label.is_some(), text == "main.rs" || width >= 240);
        if let Some(label) = label {
            if text == "main.rs" {
                let icon = nodes
                    .iter()
                    .find(|p| {
                        p.crumb.label.starts_with("icon.file-icon ")
                            && p.bounds.right() <= label.bounds.left()
                            && p.bounds.top() < label.bounds.bottom()
                            && p.bounds.bottom() > label.bounds.top()
                    })
                    .unwrap();
                eprintln!(
                    "width-first,GPUI,{phase},{width},{},icon,{:?}",
                    app.inspector.frame(),
                    icon.bounds
                );
            }
            assert_eq!(label.visible.intersect(&pane), label.bounds);
            assert!(label.bounds.size.width > px(0.) && label.bounds.size.height > px(0.));
        }
    }
}

fn resize(
    window: &mut Window<'_>,
    width: i64,
    mode: Width,
    previous: &files_frame::Observation,
) -> files_frame::Observation {
    let known = mode != Width::Measured;
    let app = window.app.clone();
    let (first, start, first_views) = window.cx.update(|win, cx| {
        let start = app.read(cx).workspace.views_run();
        let before = app.read(cx).inspector.frame();
        app.update(cx, |app, cx| {
            app.workspace.send(SHELL, SHELL, Data::Integer(width));
            cx.notify();
        });
        win.refresh();
        win.draw(cx).clear(cx);
        let app = app.read(cx);
        if known {
            assert_eq!(app.inspector.frame(), before + 1);
            check_labels(app, "first", width);
        }
        (
            observe(&app.workspace),
            start,
            app.workspace.views_run() - start,
        )
    });
    if known {
        first.check_first(width);
    }
    first.record(
        "GPUI",
        "first",
        width,
        window.bounds("pane").size.width.into(),
    );
    window.settle();
    let allocated = window.bounds("pane").size.width;
    assert_eq!(allocated, px(width as f32));
    let (runs, settled) = window.cx.read_entity(&app, |app, _| {
        if known {
            check_labels(app, "settled", width);
        }
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let state = ws.slot(FILES).unwrap().state().unwrap().unwrap();
        assert_eq!(
            state.get("paneWidth").and_then(Data::as_f64),
            (!known).then_some(width.min(240) as f64)
        );
        assert_eq!(state.get("selected"), Some(&Data::from("src/main.rs")));
        let settled = labels(ws, FILES);
        let observed = files_frame::Observation::read(ws, FILES, !settled.is_empty());
        observed.record("GPUI", "settled", width, allocated.into());
        observed.check_settled(&first, width);
        if width >= 240 {
            assert_eq!(settled, ["12 KB", "0 B"]);
        } else {
            assert!(settled.is_empty());
        }
        assert!(labels(ws, "explorer").is_empty());
        (ws.views_run(), observed)
    });
    if mode == Width::Band {
        settled.check_band("GPUI", width, previous, &first, first_views, runs - start);
    }
    window.settle();
    window
        .cx
        .read_entity(&app, |app, _| assert_eq!(app.workspace.views_run(), runs));
    settled
}

#[gpui_kit::test]
fn files_sizes_follow_the_allocated_pane(cx: &mut TestAppContext) {
    check_widths(cx, Width::Measured);
}

#[gpui_kit::test]
fn files_known_width_on_first_draw(cx: &mut TestAppContext) {
    check_widths(cx, Width::Exact);
}

#[gpui_kit::test]
fn files_width_band_on_first_draw(cx: &mut TestAppContext) {
    check_widths(cx, Width::Band);
}

#[gpui_kit::test]
fn files_width_band_follows_the_modules_minimum(cx: &mut TestAppContext) {
    // Only the mounted module changes. The unchanged shell starts at 241.
    let source =
        files_frame::SOURCE.replace("local SIZE_MIN_WIDTH = 240", "local SIZE_MIN_WIDTH = 242");
    let window = open_panes(cx, &source, Width::Band);
    window.app.update(window.cx, |app, _| {
        let ws = &mut app.workspace;
        assert!(labels(ws, FILES).is_empty());
        let before = ws.views_run();
        ws.send(SHELL, SHELL, Data::Integer(240));
        assert_eq!(ws.views_run(), before + 1);
        ws.send(SHELL, SHELL, Data::Integer(242));
        assert_eq!(labels(ws, FILES), ["12 KB", "0 B"]);
        assert_eq!(ws.views_run(), before + 3);
    });
}

fn open_panes<'a>(cx: &'a mut TestAppContext, source: &str, mode: Width) -> Window<'a> {
    let dir = folder(mode.shell().unwrap_or(HOST));
    let path = dir.path().join("mods/explorer");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("main.luau"), source).unwrap();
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
    window
}

fn check_widths(cx: &mut TestAppContext, mode: Width) {
    let known = mode != Width::Measured;
    let mut window = open_panes(cx, files_frame::SOURCE, mode);
    let pane = window.bounds("pane");
    // The sidebar has another tree root below its panel title.
    window.click_at(point(pane.center().x, pane.top() + px(44.)));
    assert!(
        window
            .cx
            .update(|win, cx| window.app.read(cx).inputs.any_focused(win, cx))
    );
    let focus = window.cx.update(|win, cx| win.focused(cx).unwrap());
    window.keys("down down");
    let cursor = window
        .cx
        .read_entity(&window.app, |app, _| observe(&app.workspace));
    cursor.record(
        "GPUI",
        "cursor",
        241,
        window.bounds("pane").size.width.into(),
    );
    window.keys("enter");
    let selected = window
        .cx
        .read_entity(&window.app, |app, _| observe(&app.workspace));
    selected.check_enter(&cursor);
    selected.record(
        "GPUI",
        "enter",
        241,
        window.bounds("pane").size.width.into(),
    );
    if known {
        window.cx.dispatch_action(crate::actions::Inspect);
        window.settle();
    }
    let mut previous = selected;
    for &width in mode.steps() {
        previous = resize(&mut window, width, mode, &previous);
        assert!(window.cx.update(|win, _| focus.is_focused(win)));
    }
    if known {
        window.cx.dispatch_action(crate::actions::Inspect);
        window.settle();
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

#[gpui_kit::test]
#[ignore = "headless Files timing, run in isolation"]
fn files_width_cost(cx: &mut TestAppContext) {
    measure_widths(cx, Study::First);
}

#[gpui_kit::test]
#[ignore = "headless Files timing, run in isolation"]
fn files_width_band_cost(cx: &mut TestAppContext) {
    measure_widths(cx, Study::Band);
}

fn measure_widths(cx: &mut TestAppContext, study: Study) {
    use std::time::Instant;
    study.variants(|version, source, mode| {
        let mut app = cx.new_app();
        let w = open_panes(&mut app, source, mode);
        study.samples("GPUI", version, |width| {
            let before = w.cx.read_entity(&w.app, |app, _| app.workspace.views_run());
            let start = Instant::now();
            w.cx.update(|win, cx| {
                w.app.update(cx, |app, cx| {
                    app.workspace.send(SHELL, SHELL, Data::Integer(width));
                    cx.notify();
                });
                win.refresh();
                win.draw(cx).clear(cx);
            });
            let first = start.elapsed();
            w.cx.update(|win, cx| {
                win.refresh();
                win.draw(cx).clear(cx);
            });
            let both = start.elapsed();
            let views = w.cx.read_entity(&w.app, |app, _| app.workspace.views_run());
            (first, both, views - before)
        });
        w.cx.read_entity(&w.app, |app, _| {
            assert_eq!(labels(&app.workspace, FILES), ["12 KB", "0 B"])
        });
    });
}
