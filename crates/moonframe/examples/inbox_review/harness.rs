//! Exercise the example's real line reader and writer over a private stream.
#[path = "console.rs"]
mod console;
pub use console::{FILE, project};
use {
    moonframe_core::{Data, Node, Workspace},
    moonframe_providers::window_agent::WindowAgent,
    serde_json::{Value, json},
    std::{
        fs,
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        path::Path,
        thread,
        time::Instant,
    },
};

include!("../review/stream.rs");

const OLD: &str = "Draft: ";
const NEW: &str = "Unsent draft: ";
const SENTENCE: &str = "Can we move our call to 2?";

pub fn selected(ws: &Workspace, id: &str) {
    assert!(ws.problems().is_empty(), "unexpected mod error");
    let state = ws.slot("inbox").unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("selected").and_then(Data::as_str), Some(id));
    let list = ws.list("inbox", "threads").unwrap();
    let rows: Vec<_> = list
        .rows
        .iter()
        .filter(|row| matches!(row, Node::Stack(s) if s.selected))
        .map(|row| row.semantic_action().unwrap())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].action, "inbox.open");
}

pub fn journey<W>(
    w: &mut W,
    path: &Path,
    mut pipe: UnixStream,
    mut receive: impl FnMut(&mut W, usize) -> String,
    mut click: impl FnMut(&mut W, &str),
    mut reload: impl FnMut(&mut W),
    mut inspect: impl FnMut(&mut W, &str, &str) -> Value,
) {
    let before = fs::read_to_string(path).unwrap();
    let after = before.replace("\"Draft: \"", "\"Unsent draft: \"");
    assert_ne!(before, after);
    let mut draw = |w: &mut W, id: &str, prefix: &str| {
        let sample = inspect(w, id, &format!("{prefix}{SENTENCE}"));
        eprintln!(
            "inbox_draw {}",
            json!({"selected":id,"prefix":prefix,"sample":sample})
        );
    };
    let mut ask = |w: &mut W, command: &str, expected: &str, wakes| {
        let start = Instant::now();
        if !command.is_empty() {
            writeln!(pipe, "{command}").unwrap();
        }
        let answer = receive(w, wakes);
        assert!(!answer.contains(SENTENCE));
        eprintln!(
            "inbox_reply {}",
            json!({"command":command,"answer":answer,"elapsed_us":start.elapsed().as_micros()})
        );
        assert!(
            answer.starts_with(&format!("review {expected}")),
            "{answer}"
        );
    };
    ask(w, "", "connected", 0);
    ask(w, "preview", "error select a conversation", 1);
    ask(w, "undo", "error wrong direction", 0);
    click(w, "Kai Chen");
    ask(w, "preview", "ready 1 apply", 2);
    ask(w, "approve 999", "error wrong review id", 0);
    ask(w, "decline 1", "declined 1", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    draw(w, "2", OLD);
    ask(w, "preview", "ready 2 apply", 2);
    click(w, "Nora Bell");
    ask(w, "approve 2", "stale 2", 1);
    ask(w, "approve 2", "error wrong review id", 0);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    draw(w, "3", OLD);
    ask(w, "preview", "ready 3 apply", 2);
    ask(w, "approve 3", "written 3", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), after);
    reload(w);
    ask(w, "status", "loaded applied", 1);
    draw(w, "3", NEW);
    click(w, "Amir Hassan");
    ask(w, "undo", "ready 4 undo", 2);
    ask(w, "approve 3", "error wrong review id", 0);
    assert_eq!(fs::read_to_string(path).unwrap(), after);
    draw(w, "4", NEW);
    ask(w, "approve 4", "written 4", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    reload(w);
    ask(w, "status", "loaded original", 1);
    draw(w, "4", OLD);
    pipe.shutdown(std::net::Shutdown::Write).unwrap();
}
