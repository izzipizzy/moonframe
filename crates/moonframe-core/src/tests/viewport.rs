//! Core supplies row geometry and input targets. A buffered row may have a
//! semantic action even when no part of it intersects the current clip.
use {
    crate::{
        Acting, Action, AppLayer, Data, List, ListScroll, ListWindow, Node, Paint, Part, Roots,
        RowHeights, SemanticAction, Token, ViewAct, WindowState, Workspace, tests::app,
    },
    std::path::Path,
};

#[derive(Clone, Copy, Debug)]
struct Viewport {
    scroll: f32,
    height: f32,
    padding: f32,
}

impl Viewport {
    // Reference: place every source row in screen coordinates, without
    // consulting the list, its prefix sums, or the candidate range.
    fn visible(self, source: &[f32]) -> Vec<usize> {
        let mut y = self.padding - self.scroll;
        let mut indices = Vec::new();
        for (index, height) in source.iter().enumerate() {
            let top = y;
            y += height;
            if top.max(0.0) < y.min(self.height) {
                indices.push(index);
            }
        }
        indices
    }

    fn check(self, rows: &RowHeights, source: &[f32]) -> Vec<usize> {
        let count = source.len();
        let start = self.scroll - self.padding;
        let end = start + self.height;
        // shown() is conservative. Clip its candidates before comparing.
        let candidates = rows.shown(start, self.height, count);
        assert!(candidates.end <= count);
        let actual: Vec<_> = candidates
            .filter(|&i| rows.top(i) < end && rows.top(i) + rows.height(i) > start)
            .collect();
        let expected = self.visible(source);
        assert_eq!(actual, expected, "{self:?} {source:?}");
        for &i in &expected {
            let top: f32 = source[..i].iter().sum();
            let first = start.max(top);
            let last = end.min(top + source[i]);
            for y in [first, last - 0.25] {
                assert_eq!(rows.at(y, count), i, "{self:?} at {y} in {source:?}");
            }
        }
        actual
    }
}

#[test]
fn clipped_rows_and_reveals_match_a_linear_walk() {
    let variable = [12.5, 1.0, 38.75, 4.25, 16.0, 7.5];
    for (rows, source) in [
        (RowHeights::Same(16.0), &[16.0; 6][..]),
        (RowHeights::each(variable), &variable[..]),
        (RowHeights::each([]), &[][..]),
    ] {
        let count = source.len();
        let total: f32 = source.iter().sum();
        assert_eq!(rows.total(count), total);
        for padding in [0.0, 7.25] {
            // All dimensions are exact multiples of a quarter point. Sweep
            // both sides of every boundary, including empty space at the end.
            for tick in 0u16..=420 {
                let scroll = f32::from(tick) / 4.0;
                for height in [0.25, 8.5, 16.0, 43.25, 128.0] {
                    let viewport = Viewport {
                        scroll,
                        height,
                        padding,
                    };
                    viewport.check(&rows, source);
                    for (i, size) in source.iter().enumerate() {
                        // Project onto the interval of offsets showing the
                        // whole row. A taller row can only align its top.
                        let top = padding + source[..i].iter().sum::<f32>();
                        let nearest = scroll.clamp(top + (size - height).min(0.0), top);
                        let reveal = ListScroll::Row(i + 1);
                        assert_eq!(
                            reveal.offset(scroll, height, padding, &rows, count),
                            nearest,
                            "{viewport:?} row {i} in {source:?}"
                        );
                    }
                }
            }
        }
    }
}

const INBOX: &str = r#"
local conversations = use "conversation-list"
return mod {
    keys = { enter = "open" },
    update = function(state, msg)
        if type(msg) == "table" then return msg.pick or msg.preview end
        return state
    end,
    view = function(state, app)
        local small = (app.window.width or 900) < 600
        return ui.column {
            ui.input { id = "search", focus = small, submit = "find", placeholder = "Search" },
            ui.column {
                height = (app.window.height or 384) - (if app.expanded then 64 else 256),
                conversations {
                    list_id = "threads", conversations = app.items or {}, selected = state,
                    reuse_rows = app.reuse, action = "inbox.open",
                    event = if small then "preview" else "pick",
                },
            },
        }
    end,
}
"#;

fn inbox(root: &Path, reuse: bool) -> Workspace {
    let roots = Roots::bundled(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        vec![],
        AppLayer {
            path: root.to_owned(),
            keep: vec![],
        },
    );
    let mut ws =
        Workspace::open_for_window(roots, false, None, [("messaging".to_owned(), true)].into());
    ws.set_host("reuse", Data::Bool(reuse));
    ws
}

fn threads(ws: &Workspace) -> Result<&List, String> {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.list("inbox", "threads")
        .ok_or_else(|| "missing conversations".into())
}

fn reference(id: &str) -> String {
    SemanticAction {
        action: "inbox.open".into(),
        id: id.into(),
    }
    .reference("inbox")
}

fn act(ws: &Workspace, id: &str, action: ViewAct) -> Result<Acting, String> {
    ws.view_act("inbox", &|_| true, &reference(id), &action)
}

fn check_inbox(
    ws: &Workspace,
    full: &Workspace,
    window: ListWindow,
    scroll: f32,
    height: f32,
    focus: bool,
    selected: Option<&str>,
) -> Result<Vec<String>, String> {
    let list = threads(ws)?;
    let all = threads(full)?;
    assert_eq!((all.start, all.rows.len()), (0, list.count));
    let built = window.range(list.count);
    assert_eq!(list.start, built.start);
    assert_eq!(list.rows, all.rows[built.clone()]);
    let slot = ws.slot("inbox").ok_or("missing inbox")?;
    let Some(Node::Stack(root)) = slot.view() else {
        return Err("missing inbox column".into());
    };
    let [Node::Input(input), Node::Stack(pane)] = root.children.as_slice() else {
        return Err("missing search field or pane".into());
    };
    assert_eq!(input.focus, focus);
    assert_eq!(pane.frame.height, Some(height));
    let tree = ws.view_tree("inbox", &|_| true, &|_, _| None)?;
    let field = tree
        .nodes
        .iter()
        .find(|node| node.role == "textbox")
        .ok_or("missing search")?;
    let enter = ViewAct::Press("enter".into());
    assert_eq!(
        ws.view_act("inbox", &|_| true, &field.reference, &enter)?,
        Acting::FieldKey {
            owner: "inbox".into(),
            id: Some("search".into()),
            to: None,
            msg: Some(Data::from("find")),
            browser: None,
            value: String::new(),
        }
    );
    let viewport = Viewport {
        scroll,
        height,
        padding: 0.0,
    };
    let mut visible = Vec::new();
    for i in viewport.check(&list.row_height, &vec![64.0; list.count]) {
        assert!(built.contains(&i), "missing row {i} in {built:?}");
        let row = &list.rows[i - list.start];
        let id = &row.semantic_action().ok_or("missing conversation id")?.id;
        let Node::Stack(stack) = row else {
            return Err("missing conversation row".into());
        };
        let style = ws
            .stylesheet()
            .resolve(Part::Row, &stack.look, stack.selected, slot.rules());
        let active = selected == Some(id);
        assert_eq!(stack.selected, active);
        assert_eq!(
            style.base.background.map(|color| color.paint),
            active.then_some(Paint::Token(Token::Accent))
        );
        let send = |msg| Acting::Send {
            owner: "inbox".into(),
            action: Action::Send { to: None, msg },
        };
        let event = if focus {
            "preview"
        } else {
            "pick"
        };
        assert_eq!(
            act(ws, id, ViewAct::Click)?,
            send(Data::map([(event, Data::from(id.clone()))]))
        );
        assert_eq!(act(ws, id, enter.clone())?, send(Data::from("open")));
        visible.push(id.clone());
    }
    Ok(visible)
}

#[test]
fn first_grown_pane_and_retargeted_rows_match_the_full_inbox() -> Result<(), String> {
    let dir = app(&[("inbox", INBOX)]);
    let mut ws = inbox(dir.path(), true);
    let mut full = inbox(dir.path(), false);
    // The control fits entirely in FIRST. Never scroll or splice its list.
    let mut items: Vec<_> = (0..24)
        .map(|i| {
            Data::map([
                ("id", Data::from(i.to_string())),
                ("name", Data::from("Same")),
            ])
        })
        .collect();
    let size = |width, height| WindowState {
        size: Some((width, height)),
        ..WindowState::default()
    };
    for owner in [&mut ws, &mut full] {
        owner.set_window(size(860, 384));
        owner.set_host("items", Data::List(items.clone()));
    }
    let window = ListWindow { start: 2, len: 8 };
    let before = ws.views_run();
    assert!(ws.set_list_window("inbox", "threads", window));
    assert_eq!(ws.views_run(), before);
    let scroll = 129.5;
    assert_eq!(
        check_inbox(&ws, &full, window, scroll, 128.0, false, None)?,
        ["2", "3", "4"]
    );

    // Select the 1.5-point sliver at the bottom, then grow just the pane.
    for owner in [&mut ws, &mut full] {
        let Acting::Send {
            owner: name,
            action,
        } = act(owner, "4", ViewAct::Click)?
        else {
            return Err("missing click".into());
        };
        owner.dispatch(&name, &action);
        owner.set_host("expanded", Data::Bool(true));
    }
    assert_eq!(
        check_inbox(&ws, &full, window, scroll, 320.0, false, Some("4"))?,
        ["2", "3", "4", "5", "6", "7"]
    );

    // Same ids and list window, different focus request and click payload.
    for owner in [&mut ws, &mut full] {
        owner.set_window(size(500, 512));
    }
    assert_eq!(
        check_inbox(&ws, &full, window, scroll, 448.0, true, Some("4"))?,
        ["2", "3", "4", "5", "6", "7", "8", "9"]
    );
    let removed = threads(&ws)?
        .row_anchor(4)
        .ok_or("missing selected anchor")?;
    let next = threads(&ws)?.row_anchor(5).ok_or("missing neighbor")?;
    items.remove(4);
    for owner in [&mut ws, &mut full] {
        owner.set_host("items", Data::List(items.clone()));
    }
    let list = threads(&ws)?;
    assert_eq!(list.anchor_index(&removed), None);
    assert_eq!(list.anchor_index(&next), Some(4));
    assert_eq!(
        check_inbox(&ws, &full, window, scroll, 448.0, true, None)?,
        ["2", "3", "5", "6", "7", "8", "9", "10"]
    );
    for action in [ViewAct::Click, ViewAct::Press("enter".into())] {
        assert!(act(&ws, "4", action).is_err());
    }

    let end = ListScroll::Row(list.count).offset(scroll, 448.0, 0.0, &list.row_height, list.count);
    let tail = ListWindow {
        start: items.len() - 7,
        len: 8,
    };
    let before = ws.views_run();
    assert!(ws.set_list_window("inbox", "threads", tail));
    assert_eq!(ws.views_run(), before);
    assert_eq!(check_inbox(&ws, &full, tail, end, 448.0, true, None)?, [
        "17", "18", "19", "20", "21", "22", "23"
    ]);
    assert!(act(&ws, "5", ViewAct::Click).is_err());
    assert_eq!(threads(&ws)?.anchor_index(&next), None);
    Ok(())
}

#[test]
fn removing_a_tall_key_changes_the_target_at_the_same_point() -> Result<(), String> {
    let dir = app(&[(
        "inbox",
        r#"
        return mod { view = function(_, app)
            local ids = { "a", "b", "c", "d", "e", "f" }
            local heights = { a = 20, b = 16, c = 48, d = 36, e = 24, f = 32 }
            if app.removed then table.remove(ids, 3) end
            return ui.list {
                id = "threads", count = #ids,
                row_height = function(i) return heights[ids[i]] end,
                row = function(i)
                    local id = ids[i]
                    return ui.row { key = id, semantic = { action = "inbox.open", id = id },
                        msg = { id = id, position = i }, ui.text(id) }
                end,
            }
        end }
    "#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    assert!(ws.set_list_window("inbox", "threads", ListWindow { start: 1, len: 4 }));
    let viewport = Viewport {
        padding: 7.0,
        scroll: 29.0,
        height: 52.0,
    };
    let hit = |ws: &Workspace, expected: &str| -> Result<(), String> {
        let list = threads(ws)?;
        // b starts two points above the clip and ends at y=14. Hit
        // the first point of its successor, exactly on their boundary.
        let index = list
            .row_height
            .at(viewport.scroll - viewport.padding + 14.0, list.count);
        assert_eq!(index, 2);
        let row = &list.rows[index - list.start];
        let id = &row.semantic_action().ok_or("missing action")?.id;
        assert_eq!(id, expected);
        assert_eq!(act(ws, id, ViewAct::Click)?, Acting::Send {
            owner: "inbox".into(),
            action: Action::Send {
                to: None,
                msg: Data::map([("id", Data::from(expected)), ("position", Data::Integer(3))]),
            },
        });
        Ok(())
    };
    let list = threads(&ws)?;
    let removed = list.row_anchor(2).ok_or("missing c")?;
    let shifted = list.row_anchor(3).ok_or("missing d")?;
    assert_eq!(removed, crate::ListAnchor::Explicit("c".into()));
    assert_eq!(shifted, crate::ListAnchor::Explicit("d".into()));
    assert_eq!(
        viewport.check(&list.row_height, &[20., 16., 48., 36., 24., 32.]),
        [1, 2]
    );
    hit(&ws, "c")?;

    ws.set_host("removed", Data::Bool(true));
    let list = threads(&ws)?;
    assert_eq!(list.anchor_index(&removed), None);
    assert_eq!(list.anchor_index(&shifted), Some(2));
    assert!(act(&ws, "c", ViewAct::Click).is_err());
    assert_eq!(
        viewport.check(&list.row_height, &[20., 16., 36., 24., 32.]),
        [1, 2, 3]
    );
    hit(&ws, "d")
}
