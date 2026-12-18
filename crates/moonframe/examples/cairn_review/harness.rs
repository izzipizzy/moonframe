//! Exercise the example's real line reader and writer over a private stream.
#[path = "console.rs"]
mod console;
pub use console::{FILE, project};
use {
    moonframe_core::{Data, Workspace},
    moonframe_providers::window_agent::WindowAgent,
    serde_json::{Value, json},
    std::{
        fs,
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        path::Path,
        thread,
        time::{Duration, Instant},
    },
};

pub const OWNER: &str = "palette/command-palette#main";

include!("../review/stream.rs");

pub fn check(ws: &Workspace, query: &str) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert_eq!(
        ws.slot("palette")
            .unwrap()
            .state()
            .unwrap()
            .unwrap()
            .get("open"),
        Some(&Data::from(true))
    );
    assert_eq!(
        ws.slot(OWNER)
            .unwrap()
            .state()
            .unwrap()
            .unwrap()
            .get("query")
            .and_then(Data::as_str),
        Some(query)
    );
}

pub fn journey<W>(
    w: &mut W,
    path: &Path,
    mut pipe: UnixStream,
    mut receive: impl FnMut(&mut W, usize) -> String,
    mut type_text: impl FnMut(&mut W, &str),
    mut reload: impl FnMut(&mut W),
    mut observe: impl FnMut(&mut W, &str, &str) -> Value,
) {
    let before = fs::read_to_string(path).unwrap();
    let original = "No matching commands";
    let changed = "No commands found";
    let after = before.replace("\"No matching commands\"", "\"No commands found\"");
    let mut ask = |w: &mut W, command: &str, expected: &str, wakes| {
        let begin = Instant::now();
        if !command.is_empty() {
            writeln!(pipe, "{command}").unwrap();
        }
        let answer = receive(w, wakes);
        assert!(begin.elapsed() < Duration::from_secs(15));
        eprintln!(
            "interactive_reply {}",
            json!({"command":command,"answer":answer,"elapsed_us":begin.elapsed().as_micros()})
        );
        assert!(
            answer.starts_with(&format!("review {expected}")),
            "{answer}"
        );
        assert!(command.is_empty() || !answer.contains("zzq"));
    };
    ask(w, "", "connected", 0);
    ask(w, "undo", "error wrong direction", 0);
    ask(w, "preview", "error no eligible empty label", 2);
    type_text(w, "zzq");
    ask(w, "preview", "ready 1 apply", 2);
    ask(w, "approve 999", "error wrong review id", 0);
    ask(w, "decline 1", "declined 1", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    eprintln!("interactive_draw {}", observe(w, "zzq", original));
    ask(w, "preview", "ready 2 apply", 2);
    type_text(w, "x");
    ask(w, "approve 2", "stale 2", 1);
    ask(w, "approve 2", "error wrong review id", 0);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    eprintln!("interactive_draw {}", observe(w, "zzqx", original));
    ask(w, "preview", "ready 3 apply", 2);
    ask(w, "approve 3", "written 3", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), after);
    reload(w);
    ask(w, "status", "loaded applied", 1);
    eprintln!("interactive_draw {}", observe(w, "zzqx", changed));
    type_text(w, "-more");
    ask(w, "undo", "ready 4 undo", 2);
    assert_eq!(fs::read_to_string(path).unwrap(), after);
    ask(w, "approve 4", "written 4", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    reload(w);
    ask(w, "status", "loaded original", 1);
    eprintln!("interactive_draw {}", observe(w, "zzqx-more", original));
    pipe.shutdown(std::net::Shutdown::Write).unwrap();
}
