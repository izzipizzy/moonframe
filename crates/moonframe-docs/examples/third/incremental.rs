//! Exercise the Library with the same provider page on both sides. Only the
//! reference gets a full delivery to rebuild at each new scroll position.
use {
    crate::{LIBRARY, Note, PAGE, Result, WINDOW, deliver, open, validate, variant},
    moonframe_core::{ListWindow, Node, Paint, Part, Token, Workspace},
    std::fs,
};

fn scroll(ws: &mut Workspace, fresh: &mut Workspace, notes: &[Note], start: usize) -> Result<()> {
    let window = ListWindow { start, len: WINDOW };
    let before = ws.views_run();
    assert!(ws.set_list_window("library", "notes", window));
    assert_eq!(ws.views_run(), before);

    fresh.set_list_window("library", "notes", window);
    let prior = fresh.views_run();
    deliver(fresh, notes, None)?;
    assert!(fresh.views_run() > prior);
    let list = ws.list("library", "notes").ok_or("missing notes")?;
    assert_eq!((list.start, list.rows.len()), (start, WINDOW));
    let actual = ws
        .slot("library")
        .and_then(|slot| slot.view())
        .ok_or("no Library")?;
    if Some(actual) != fresh.slot("library").and_then(|slot| slot.view()) {
        return Err(format!("scrolled Library differs at {start}").into());
    }
    for app in [ws, fresh] {
        assert!(app.problems().is_empty(), "{:?}", app.problems());
        assert!(app.take_outbox().is_empty());
    }
    Ok(())
}

#[test]
fn incremental_library_refills_from_latest_order_and_content() -> Result<()> {
    let (_dir, mut ws) = open(&variant(LIBRARY)?)?;
    let (_reference, mut fresh) = open(LIBRARY)?;
    let mut notes: Vec<_> = (0..PAGE).map(Note::new).collect();
    let selected = notes[0].path.clone();
    for app in [&mut ws, &mut fresh] {
        deliver(app, &notes, None)?;
    }
    validate(&mut ws, &mut fresh, &notes, &selected, true)?;
    scroll(&mut ws, &mut fresh, &notes, 1)?;
    scroll(&mut ws, &mut fresh, &notes, WINDOW * 2)?;

    // Edit an unseen path and move the active row while the window is away.
    // Returning must invoke the latest closure even if visible rows were equal.
    let away = ws.list("library", "notes").ok_or("missing notes")?.clone();
    notes[1].excerpt = "Revised while away".into();
    notes[..WINDOW].rotate_left(1);
    for app in [&mut ws, &mut fresh] {
        deliver(app, &notes, None)?;
    }
    for app in [&ws, &fresh] {
        if app.list("library", "notes") != Some(&away) {
            return Err("offscreen edit changed the built window".into());
        }
    }
    scroll(&mut ws, &mut fresh, &notes, 0)?;
    validate(&mut ws, &mut fresh, &notes, &selected, false)?;
    for app in [&mut ws, &mut fresh] {
        deliver(app, &notes, Some(0))?;
    }
    validate(&mut ws, &mut fresh, &notes, &notes[0].path, true)?;
    Ok(())
}

fn selected_row(ws: &Workspace) -> Result<(&Node, Paint)> {
    let slot = ws.slot("library").ok_or("missing Library")?;
    let row = ws
        .list("library", "notes")
        .and_then(|list| list.rows.first())
        .ok_or("missing row")?;
    let Node::Stack(stack) = row else {
        return Err("expected note column".into());
    };
    assert!(stack.selected);
    let style = ws
        .stylesheet()
        .resolve(Part::Column, &stack.look, stack.selected, slot.rules());
    Ok((row, style.base.background.ok_or("missing highlight")?.paint))
}

#[test]
fn incremental_library_equal_nodes_need_new_selected_style() -> Result<()> {
    let (dir, mut ws) = open(&variant(LIBRARY)?)?;
    let (reference, mut fresh) = open(LIBRARY)?;
    let notes: Vec<_> = (0..PAGE).map(Note::new).collect();
    for app in [&mut ws, &mut fresh] {
        deliver(app, &notes, None)?;
    }
    validate(&mut ws, &mut fresh, &notes, &notes[0].path, true)?;
    let (row, paint) = selected_row(&ws)?;
    let before = row.clone();
    assert_eq!(paint, Paint::Token(Token::ListActive));

    for (root, app) in [(dir.path(), &mut ws), (reference.path(), &mut fresh)] {
        let path = root.join("style.luau");
        let style = fs::read_to_string(&path)?.replace(
            r#"[".note-row:selected"] = { background = "list-active" }"#,
            r#"[".note-row:selected"] = { background = "danger" }"#,
        );
        fs::write(path, style)?;
        app.reload();
        assert!(app.style_error().is_none());
    }
    // Library discards its pages on reload and asks for them again.
    let watches = ws.take_outbox();
    assert!(!watches.is_empty());
    assert_eq!(watches, fresh.take_outbox());
    for app in [&mut ws, &mut fresh] {
        deliver(app, &notes, None)?;
        let (row, paint) = selected_row(app)?;
        assert_eq!(row, &before);
        assert_eq!(paint, Paint::Token(Token::Danger));
    }
    validate(&mut ws, &mut fresh, &notes, &notes[0].path, false)?;
    Ok(())
}
