//! Drive the shipped Player through its real view, control and private reply routes.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{
        Action, Data, DesktopCommand, DesktopRequest, DesktopScope, Node, Request, SHELL, Workspace,
    },
    std::fs,
    tempfile::TempDir,
};

const PLAYER: &str = include_str!("../../../examples/player/main.luau");

fn open() -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.luau"), PLAYER).unwrap();
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

#[derive(Default, Debug)]
struct Surface {
    text: Vec<String>,
    drops: Vec<Data>,
    stop: Option<Action>,
}

impl Surface {
    fn collect(&mut self, node: &Node) {
        match node {
            Node::Stack(stack) => {
                if let Some(pointer) = &stack.pointer {
                    assert!(!pointer.hover);
                    if let Some(target) = &pointer.drop {
                        assert!(stack.frame.grow);
                        self.drops.push(target.clone());
                    }
                }
                for child in &stack.children {
                    self.collect(child);
                }
            },
            Node::Text(label) => self.text.push(label.text.clone()),
            Node::Button(button) if button.label == "Stop" && !button.disabled => {
                self.stop = Some(button.action.clone().unwrap());
            },
            _ => {},
        }
    }
}

fn surface(ws: &Workspace, expected: &str) -> Surface {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let mut view = Surface::default();
    view.collect(ws.slot(SHELL).unwrap().view().unwrap());
    assert!(view.text.iter().any(|s| s.contains(expected)), "{view:?}");
    view
}

fn message(request: &str, op: &str, seq: &str, state: &str, code: &str) -> Data {
    Data::map([(
        "desktop",
        Data::map([
            ("request", Data::from(request)),
            ("op", op.into()),
            ("seq", seq.into()),
            ("state", state.into()),
            (
                "code",
                if code.is_empty() {
                    Data::Nil
                } else {
                    code.into()
                },
            ),
        ]),
    )])
}

fn reply(ws: &mut Workspace, request: &str, op: &str, seq: &str, state: &str, code: &str) {
    let generation = ws.desktop_generation(SHELL).unwrap();
    assert!(ws.reply_desktop(SHELL, generation, message(request, op, seq, state, code)));
}

#[test]
fn only_drop_playback_enables_the_single_target() {
    let (_dir, mut ws) = open();
    assert_eq!(ws.desktop_commands(), &[DesktopCommand {
        id: "audio.play-object".into(),
        title_key: "player.play".into(),
        scope: DesktopScope::App,
        kind: "audio".into(),
        representation: "audio/wav".into(),
        effect: "preview".into(),
    }]);
    for (available, features) in [
        (false, &[][..]),
        (true, &["playback"][..]),
        (false, &["drop_playback"][..]),
    ] {
        ws.set_desktop(available, features);
        reply(&mut ws, "disabled", "op", "1", "accepted", "");
        let view = surface(&ws, "Play with Player");
        assert!(view.drops.is_empty() && view.stop.is_none());
    }
    ws.set_desktop(true, &["drop_playback"]);
    ws.send(
        "provider:forged",
        SHELL,
        message("fake", "op", "1", "accepted", ""),
    );
    let view = surface(&ws, "Drop a WAV");
    assert_eq!(view.drops, [Data::map([(
        "desktop_command",
        Data::from("audio.play-object")
    )])]);
    assert!(view.stop.is_none());
    assert!(ws.take_requests().is_empty());
}

#[test]
fn rejected_drop_keeps_stop_bound_to_the_loading_or_playing_preview() {
    for playing in [false, true] {
        let (_dir, mut ws) = open();
        ws.set_desktop(true, &["drop_playback"]);
        let generation = ws.desktop_generation(SHELL).unwrap();
        reply(&mut ws, "original", "first", "1", "accepted", "");
        if playing {
            reply(&mut ws, "original", "first", "2", "running", "");
        }
        reply(&mut ws, "other", "second", "1", "failed", "busy");
        surface(
            &ws,
            if playing {
                "Playing"
            } else {
                "Loading"
            },
        );
        let stop = surface(&ws, "busy").stop.unwrap();
        ws.dispatch(SHELL, &stop);
        ws.dispatch(SHELL, &stop);
        assert_eq!(ws.take_requests(), [(
            SHELL.into(),
            Request::Desktop(DesktopRequest::Cancel {
                generation,
                request: "original".into(),
                op: "first".into(),
            })
        )]);
        reply(&mut ws, "original", "first", "2", "running", "");
        assert!(surface(&ws, "Stopping").stop.is_none());
        reply(&mut ws, "original", "first", "3", "cancelled", "");
        assert!(surface(&ws, "Stopped").stop.is_none());
    }
}

#[test]
fn stale_replies_and_old_controls_cannot_replace_the_current_preview() {
    let (_dir, mut ws) = open();
    ws.set_desktop(true, &["drop_playback"]);
    reply(&mut ws, "bad", "a", "1", "failed", "unsupported");
    assert!(surface(&ws, "supported WAV").stop.is_none());
    reply(&mut ws, "one", "b", "1", "accepted", "");
    let old = surface(&ws, "Loading").stop.unwrap();
    reply(&mut ws, "one", "b", "3", "failed", "invalid");
    assert!(surface(&ws, "valid WAV").stop.is_none());
    reply(&mut ws, "two", "c", "1", "accepted", "");
    reply(&mut ws, "two", "c", "2", "running", "");
    reply(&mut ws, "one", "b", "1", "accepted", "");
    reply(&mut ws, "one", "b", "3", "completed", "");
    reply(&mut ws, "two", "wrong", "3", "cancelled", "");
    reply(&mut ws, "two", "c", "1", "accepted", "");
    ws.dispatch(SHELL, &old);
    assert!(ws.take_requests().is_empty());
    assert!(surface(&ws, "Playing").stop.is_some());
    reply(&mut ws, "two", "c", "3", "completed", "");
    reply(&mut ws, "two", "c", "2", "running", "");
    assert!(surface(&ws, "Playback finished").stop.is_none());
    reply(&mut ws, "three", "d", "1", "accepted", "");
    reply(&mut ws, "three", "d", "3", "unknown", "");
    assert!(surface(&ws, "Lost contact").stop.is_none());
    assert!(ws.take_requests().is_empty());
}

#[test]
fn reload_and_host_loss_discard_controls_and_ignore_late_progress() {
    let (dir, mut ws) = open();
    ws.set_desktop(true, &["drop_playback"]);
    let generation = ws.desktop_generation(SHELL).unwrap();
    reply(&mut ws, "one", "a", "1", "accepted", "");
    assert!(surface(&ws, "Loading").stop.is_some());
    fs::write(dir.path().join("main.luau"), format!("{PLAYER}\n-- reload")).unwrap();
    ws.reload();
    assert!(!ws.reply_desktop(SHELL, generation, message("one", "a", "2", "running", "")));
    assert!(surface(&ws, "Drop a WAV").stop.is_none());
    reply(&mut ws, "two", "b", "1", "accepted", "");
    let stop = surface(&ws, "Loading").stop.unwrap();
    ws.set_desktop(false, &[]);
    ws.dispatch(SHELL, &stop);
    assert!(surface(&ws, "Play with Player").drops.is_empty());
    ws.set_desktop(true, &["drop_playback"]);
    reply(&mut ws, "two", "b", "2", "running", "");
    assert!(surface(&ws, "Drop a WAV").stop.is_none());
    assert!(ws.take_requests().is_empty());
}
