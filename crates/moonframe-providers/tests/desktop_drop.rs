//! Native drops with real Luau senders and a synthetic reader and audio backend.
#![cfg(feature = "desktop")]
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{Action, Data, DesktopRequest, Node, Request, SHELL, Workspace},
    moonframe_desktop::{Error, State},
    moonframe_providers::desktop::{DesktopHost, DesktopSession, Reply, Selection},
    std::{
        fs,
        path::{Path, PathBuf},
        sync::{
            Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
            mpsc::{self, Receiver},
        },
        thread,
        time::Duration,
    },
};

const TIMEOUT: Duration = Duration::from_secs(10);
const PLAY: &str = "audio.play-object";
const BROWSER: &str = "browser";
const PLAYER: &str = r#"
return mod {
    desktop = { commands = { {
        id = "audio.play-object", title_key = "player.play", scope = "app",
        accepts = { kind = "audio", representation = "audio/wav" }, effect = "preview",
    } } },
    init = function() return {} end,
    update = function(state, msg)
        if msg == "stop" then
            return state, { { to = "app:desktop", msg = {
                method = "cancel", request = state.active.request, op = state.active.op,
            } } }
        elseif msg.desktop then
            state.reply = msg.desktop
            if msg.desktop.state == "accepted" then state.active = msg.desktop end
        end
    end,
    view = function(_, app)
        return ui.column {
            ui.text(if app.desktop.features.drop_playback then "Drop" elseif app.desktop.features.playback then "Play" else "Off"),
            ui.mount { "browser" },
        }
    end,
}
"#;

fn open() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("mods/browser")).unwrap();
    fs::write(dir.path().join("main.luau"), PLAYER).unwrap();
    fs::write(
        dir.path().join("mods/browser/main.luau"),
        r#"
        return mod {
            init = function() return {} end,
            update = function(state, msg) state.reply = msg.desktop end,
            view = function() return ui.text "Browser" end,
        }
    "#,
    )
    .unwrap();
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert!(ws.desktop_generation(BROWSER).is_some());
    (dir, ws)
}

fn feature(ws: &Workspace) -> &str {
    let Some(Node::Stack(stack)) = ws.slot(SHELL).unwrap().view() else {
        unreachable!()
    };
    let Node::Text(label) = &stack.children[0] else {
        unreachable!()
    };
    &label.text
}

fn wav() -> PathBuf {
    std::env::temp_dir().join("private-sample.WAV")
}

fn selection(path: &Path) -> Result<Selection, Error> {
    assert_eq!(path, wav());
    let dispatch = thread::current().id();
    Ok(Selection {
        revision: 7,
        read: Box::new(move |_| {
            assert_ne!(thread::current().id(), dispatch);
            Ok(vec![1, 2, 3])
        }),
    })
}

fn play(bytes: &[u8], _: &str, _: &AtomicBool, started: &dyn Fn()) -> Result<State, Error> {
    assert_eq!(bytes, [1, 2, 3]);
    started();
    Ok(State::Completed)
}

fn host(ws: &Workspace) -> DesktopHost {
    DesktopHost::player(
        ws,
        BROWSER,
        |_, owner, ticket| {
            assert_eq!((owner, ticket), (BROWSER, "42.1.row"));
            selection(&wav())
        },
        play,
    )
    .unwrap()
}

fn main_path(ws: &Workspace) -> PathBuf {
    ws.slot(SHELL).unwrap().source().unwrap().to_owned()
}

fn native(
    session: &mut DesktopSession,
    ws: &Workspace,
    owner: &str,
    command: &str,
    paths: &[PathBuf],
) -> Receiver<Reply> {
    let (tx, rx) = mpsc::channel();
    session.drop_files(
        ws,
        owner,
        ws.desktop_generation(owner).unwrap(),
        command,
        paths,
        move |reply| {
            let _ = tx.send(reply);
        },
    );
    rx
}

fn request(
    session: &mut DesktopSession,
    ws: &Workspace,
    owner: &str,
    call: DesktopRequest,
) -> Receiver<Reply> {
    let (tx, rx) = mpsc::channel();
    session.request(ws, owner, call, move |reply| {
        let _ = tx.send(reply);
    });
    rx
}

fn choose(session: &mut DesktopSession, ws: &Workspace, owner: &str) -> Receiver<Reply> {
    request(session, ws, owner, DesktopRequest::Choose {
        generation: ws.desktop_generation(owner).unwrap(),
        request: "manual".into(),
        command: PLAY.into(),
        ticket: "42.1.row".into(),
    })
}

fn field<'a>(data: &'a Data, key: &str) -> &'a str {
    data.get(key).and_then(Data::as_str).unwrap()
}

fn receive(rx: &Receiver<Reply>, ws: &mut Workspace, owner: &str, state: &str) -> Data {
    assert!(rx.recv_timeout(TIMEOUT).unwrap().deliver(ws));
    let reply = ws.slot(owner).unwrap().state_field("reply").unwrap();
    assert_eq!(field(&reply, "state"), state, "{reply:?}");
    let Data::Map(fields) = &reply else {
        unreachable!()
    };
    assert!(
        fields
            .keys()
            .all(|k| matches!(k.as_str(), "request" | "op" | "seq" | "state" | "code"))
    );
    assert!(!format!("{reply:?}").contains("private-sample"));
    reply
}

fn failed(rx: Receiver<Reply>, ws: &mut Workspace, owner: &str, code: &str) {
    let reply = receive(&rx, ws, owner, "failed");
    assert_eq!(field(&reply, "code"), code);
    assert_eq!(field(&reply, "seq"), "1");
    assert!(matches!(
        rx.recv_timeout(TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn only_the_installed_shell_gets_drop_playback_and_cabinet_keeps_its_own_route() {
    let (_dir, mut ws) = open();
    let base = host(&ws);
    let mut unpaired = base.session(&mut ws);
    assert_eq!(feature(&ws), "Play");
    failed(
        native(&mut unpaired, &ws, SHELL, PLAY, &[wav()]),
        &mut ws,
        SHELL,
        "denied",
    );

    let paired = base.with_player_drop(main_path(&ws), selection);
    let mut player = paired.session(&mut ws);
    assert_eq!(feature(&ws), "Drop");
    for owner in [SHELL, BROWSER] {
        failed(choose(&mut player, &ws, owner), &mut ws, owner, "denied");
    }
    failed(
        native(&mut player, &ws, BROWSER, PLAY, &[wav()]),
        &mut ws,
        BROWSER,
        "denied",
    );

    // Identical declarations and child name at a different source.
    let (_other, mut copy) = open();
    let mut cabinet = paired.session(&mut copy);
    assert_eq!(feature(&copy), "Play");
    failed(
        native(&mut cabinet, &copy, SHELL, PLAY, &[wav()]),
        &mut copy,
        SHELL,
        "denied",
    );
    let rx = choose(&mut cabinet, &copy, BROWSER);
    for state in ["accepted", "running", "completed"] {
        receive(&rx, &mut copy, BROWSER, state);
    }
}

#[test]
fn validate_before_capture_and_never_consume_cabinet_retry_capacity() {
    static CAPTURES: AtomicUsize = AtomicUsize::new(0);
    let (_dir, mut ws) = open();
    let mut session = host(&ws)
        .with_player_drop(main_path(&ws), |path| {
            CAPTURES.fetch_add(1, Ordering::Relaxed);
            if path.ends_with("reject.wav") {
                return Err(Error::Stale);
            }
            selection(path)
        })
        .session(&mut ws);
    for (command, paths, code) in [
        (PLAY, vec![], "unsupported"),
        (PLAY, vec![wav(), wav()], "unsupported"),
        (PLAY, vec![PathBuf::from("relative.wav")], "denied"),
        (PLAY, vec![wav().with_extension("mp3")], "unsupported"),
        ("audio.other", vec![wav()], "denied"),
    ] {
        failed(
            native(&mut session, &ws, SHELL, command, &paths),
            &mut ws,
            SHELL,
            code,
        );
    }
    assert_eq!(CAPTURES.load(Ordering::Relaxed), 0);
    // Even repeated failures after acquiring the lease must not exhaust it.
    let rejected = [wav().with_file_name("reject.wav")];
    for _ in 0..1025 {
        let rx = native(&mut session, &ws, SHELL, PLAY, &rejected);
        drop(rx.recv_timeout(TIMEOUT).unwrap());
    }
    assert_eq!(CAPTURES.load(Ordering::Relaxed), 1025);
    let mut previous = None;
    for _ in 0..2 {
        let rx = native(&mut session, &ws, SHELL, PLAY, &[wav()]);
        let accepted = receive(&rx, &mut ws, SHELL, "accepted");
        assert_eq!(field(&accepted, "seq"), "1");
        assert_ne!(field(&accepted, "request"), field(&accepted, "op"));
        assert_ne!(previous.as_deref(), Some(field(&accepted, "request")));
        previous = Some(field(&accepted, "request").to_owned());
        for (seq, state) in [("2", "running"), ("3", "completed")] {
            let reply = receive(&rx, &mut ws, SHELL, state);
            assert_eq!(field(&reply, "seq"), seq);
            for key in ["request", "op"] {
                assert_eq!(field(&reply, key), field(&accepted, key));
            }
        }
    }
    assert_eq!(CAPTURES.load(Ordering::Relaxed), 1027);
}

#[test]
fn busy_drops_preserve_control_and_only_the_current_shell_can_cancel() {
    static GATE: Mutex<Option<Receiver<mpsc::Sender<bool>>>> = Mutex::new(None);
    static CAPTURES: AtomicUsize = AtomicUsize::new(0);
    let (tx, gate) = mpsc::channel();
    *GATE.lock().unwrap() = Some(gate);
    let (_dir, mut ws) = open();
    let host = DesktopHost::player(
        &ws,
        BROWSER,
        |_, _, _| Err(Error::Invalid),
        |_, _, stop, started| {
            let gate = GATE.lock().unwrap().take().unwrap();
            started();
            loop {
                let check = gate.recv_timeout(TIMEOUT).unwrap();
                let stopped = stop.load(Ordering::Acquire);
                check.send(stopped).unwrap();
                if stopped {
                    return Ok(State::Cancelled);
                }
            }
        },
    )
    .unwrap()
    .with_player_drop(main_path(&ws), |path| {
        CAPTURES.fetch_add(1, Ordering::Relaxed);
        selection(path)
    });
    let mut session = host.session(&mut ws);
    let rx = native(&mut session, &ws, SHELL, PLAY, &[wav()]);
    let accepted = receive(&rx, &mut ws, SHELL, "accepted");
    receive(&rx, &mut ws, SHELL, "running");
    failed(
        native(&mut session, &ws, SHELL, PLAY, &[wav()]),
        &mut ws,
        SHELL,
        "busy",
    );
    assert_eq!(CAPTURES.load(Ordering::Relaxed), 1);
    let (_other, mut cabinet) = open();
    let mut second = host.session(&mut cabinet);
    failed(
        choose(&mut second, &cabinet, BROWSER),
        &mut cabinet,
        BROWSER,
        "busy",
    );

    let stopped = || {
        let (check, observed) = mpsc::channel();
        tx.send(check).unwrap();
        observed.recv_timeout(TIMEOUT).unwrap()
    };
    let id = field(&accepted, "request");
    let op = field(&accepted, "op");
    for (owner, key, alias) in [
        (BROWSER, id, op),
        (SHELL, "wrong", op),
        (SHELL, id, "wrong"),
    ] {
        request(&mut session, &ws, owner, DesktopRequest::Cancel {
            generation: ws.desktop_generation(owner).unwrap(),
            request: key.into(),
            op: alias.into(),
        });
        assert!(!stopped());
    }
    ws.dispatch(SHELL, &Action::Send {
        to: None,
        msg: "stop".into(),
    });
    let calls = ws.take_requests();
    let [(owner, Request::Desktop(cancel))] = &calls[..] else {
        unreachable!()
    };
    request(&mut session, &ws, owner, cancel.clone());
    assert!(stopped());
    receive(&rx, &mut ws, SHELL, "cancelled");
}

#[test]
fn reload_revokes_a_pending_drop_and_rechecks_the_current_declaration() {
    static GATE: Mutex<Option<(mpsc::Sender<()>, Receiver<()>)>> = Mutex::new(None);
    let (tx, reading) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    *GATE.lock().unwrap() = Some((tx, gate));
    let (_dir, mut ws) = open();
    let source = main_path(&ws);
    let host = host(&ws).with_player_drop(source.clone(), |path| {
        let mut selection = selection(path)?;
        if let Some((tx, gate)) = GATE.lock().unwrap().take() {
            selection.read = Box::new(move |stop| {
                tx.send(()).unwrap();
                gate.recv_timeout(TIMEOUT).unwrap();
                assert!(stop.load(Ordering::Acquire));
                Ok(vec![1, 2, 3])
            });
        }
        Ok(selection)
    });
    let mut session = host.session(&mut ws);
    let generation = ws.desktop_generation(SHELL).unwrap();
    let rx = native(&mut session, &ws, SHELL, PLAY, &[wav()]);
    reading.recv_timeout(TIMEOUT).unwrap();
    fs::write(&source, PLAYER.replace("player.play", "different.title")).unwrap();
    ws.reload();
    assert_ne!(ws.desktop_generation(SHELL), Some(generation));
    resume.send(()).unwrap();
    for _ in 0..2 {
        assert!(!rx.recv_timeout(TIMEOUT).unwrap().deliver(&mut ws));
    }
    assert!(matches!(
        rx.recv_timeout(TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    session.drop_files(&ws, SHELL, generation, PLAY, &[wav()], |_| unreachable!());
    failed(
        native(&mut session, &ws, SHELL, PLAY, &[wav()]),
        &mut ws,
        SHELL,
        "denied",
    );
    drop(host.session(&mut ws));
    assert_eq!(feature(&ws), "Play");

    fs::write(&source, PLAYER).unwrap();
    ws.reload();
    let rx = native(&mut session, &ws, SHELL, PLAY, &[wav()]);
    for state in ["accepted", "running", "completed"] {
        receive(&rx, &mut ws, SHELL, state);
    }
}
