//! Exercise the actual Luau reader, dispatch and workspace reload lifecycle.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{
        Action, ActionError, ActionPermission, ActionScope, Data, DesktopRequest, DesktopScope,
        MenuEntry, Node, Request, SHELL, SemanticAction, Workspace,
    },
    std::{fs, path::Path},
};

const PLAYER: &str = r#"
local play = ui.declare_action {
    action = "player.play", id = "selection", effects = { "send" },
    available = function(ready) return ready, if ready then "available" else "unavailable" end,
}
local command = {
    id = "audio.play-object", title_key = "player.play", scope = "app",
    accepts = { kind = "audio", representation = "audio/wav" }, effect = "preview",
}
return mod {
    desktop = { commands = { command } },
    menus = { { title = "File", items = { { label = "Play", msg = play.target }, { label = "Close", command = "close-window" } } } },
    keys = { ["secondary-p"] = play.target },
    init = function() return { next = 0 } end,
    update = function(state, msg)
        if play.matches(msg) then
            state.next += 1
            return state, { { to = "app:desktop", msg = {
                method = "choose", request = "r" .. state.next,
                command = command.id, ticket = "1.3.4",
            } } }
        end
    end,
    view = function(_, app)
        return play.button(app.desktop.available and app.desktop.features.playback == true, ui.button "Play")
    end,
}
"#;

fn write(root: &Path, path: &str, src: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, src).unwrap();
}

fn open() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "main.luau", PLAYER);
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

#[test]
fn menu_key_button_and_authorized_action_queue_one_request_each() {
    let (_dir, mut ws) = open();
    let generation = ws.desktop_generation(SHELL).unwrap();
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Operate,
    };
    let target = SemanticAction {
        action: "player.play".into(),
        id: "selection".into(),
    };
    let revision = ws.view_actions(SHELL, scope).unwrap().revision;
    assert_eq!(
        ws.invoke_action(SHELL, scope, &target, &revision),
        Err(ActionError::Disabled)
    );
    ws.set_desktop(true, &["playback"]);
    assert_eq!(
        ws.invoke_action(SHELL, scope, &target, &revision),
        Err(ActionError::Stale)
    );
    let MenuEntry::Item(item) = &ws.menus()[0].items[0] else {
        unreachable!()
    };
    let menu = item.action.clone();
    ws.dispatch(SHELL, &menu);
    let key = ws.mod_keys().next().unwrap().1.0[0].1.clone();
    ws.dispatch(SHELL, &Action::Send { to: None, msg: key });
    let Node::Button(button) = ws.slot(SHELL).unwrap().view().unwrap() else {
        unreachable!()
    };
    let click = button.action.clone().unwrap();
    ws.dispatch(SHELL, &click);
    let revision = ws.view_actions(SHELL, scope).unwrap().revision;
    ws.invoke_action(SHELL, scope, &target, &revision).unwrap();
    let expected: Vec<_> = (1..=4)
        .map(|id| {
            (
                SHELL.to_string(),
                Request::Desktop(DesktopRequest::Choose {
                    request: format!("r{id}"),
                    ticket: "1.3.4".into(),
                    command: "audio.play-object".into(),
                    generation,
                }),
            )
        })
        .collect();
    assert_eq!(ws.take_requests(), expected);
    let MenuEntry::Item(item) = &ws.menus()[0].items[1] else {
        unreachable!()
    };
    let close = item.action.clone();
    assert!(ws.dispatch(SHELL, &close).is_some());
}

#[test]
fn declarations_change_only_on_successful_root_reload() {
    let (dir, mut ws) = open();
    let generation = ws.desktop_generation(SHELL);
    let command = ws.desktop_commands()[0].clone();
    assert_eq!(command.scope, DesktopScope::App);
    assert_eq!(command.representation, "audio/wav");
    for (before, after) in [
        ("{ command }", "{ command, command }"),
        ("{ command }", "{ command, extra = 3 }"),
        ("audio/wav", "/foo/wav"),
        ("kind =", "handler = 3, kind ="),
        ("scope = \"app\"", "scope = \"remote\""),
        ("effect = \"preview\"", "effect = \"send\""),
        ("title_key =", "unknown ="),
    ] {
        write(dir.path(), "main.luau", &PLAYER.replace(before, after));
        ws.reload();
        assert!(!ws.problems().is_empty(), "{after}");
        assert_eq!(ws.desktop_commands(), std::slice::from_ref(&command));
        assert_eq!(ws.desktop_generation(SHELL), generation);
    }
    write(
        dir.path(),
        "main.luau",
        &PLAYER.replace("audio/wav", "audio/flac"),
    );
    ws.reload();
    assert_eq!(ws.desktop_commands()[0].representation, "audio/flac");
    assert_ne!(ws.desktop_generation(SHELL), generation);
    write(dir.path(), "mods/player/main.luau", PLAYER);
    ws.reload();
    assert!(
        ws.slot("player")
            .unwrap()
            .error()
            .unwrap()
            .to_string()
            .contains("only the shell")
    );
}

#[test]
fn request_rejects_ambient_authority_and_cross_method_fields() {
    let cancel = Data::map([
        ("method", Data::from("cancel")),
        ("request", "r1".into()),
        ("op", "op1".into()),
    ]);
    assert!(matches!(
        Request::parse("desktop", &cancel),
        Ok(Request::Desktop(DesktopRequest::Cancel { .. }))
    ));
    for (key, value) in [
        ("generation", 3.into()),
        ("path", "/a".into()),
        ("ticket", "1".into()),
        ("window", "one".into()),
        ("op", "/x".into()),
        ("request", "".into()),
        ("request", "a".repeat(129).into()),
        ("method", "send".into()),
    ] {
        let Data::Map(mut fields) = cancel.clone() else {
            unreachable!()
        };
        fields.insert(key.into(), value);
        assert!(
            Request::parse("desktop", &Data::Map(fields)).is_err(),
            "{key}"
        );
    }
}

#[test]
fn preview_and_replacement_owners_cannot_receive_another_instances_reply() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "mods/worker/main.luau",
        r#"
        return mod {
            init = function() return { count = 0 } end,
            update = function(state, msg)
                if msg == "go" then return state, { { to = "app:desktop", msg = {
                    method = "cancel", request = "one", op = "op1",
                } } } end
                if msg.desktop then state.count += 1 end
            end,
            view = function() return ui.text "worker" end,
        }
    "#,
    );
    write(
        dir.path(),
        "components/mounter.luau",
        r#"
        return component { example = { label = "x" },
            build = function() return ui.mount { "worker", id = "same" } end }
    "#,
    );
    write(
        dir.path(),
        "main.luau",
        r#"
        return mod {
            init = function() return { shown = true } end,
            update = function(state) state.shown = not state.shown end,
            view = function(state)
                if state.shown then return ui.mount { "worker", id = "same" } end
                return ui.text "hidden"
            end,
        }
    "#,
    );
    let mut ws = Workspace::open(dir.path(), false);
    let owner = "worker#same";
    let preview = "demo:mounter/worker#same";
    assert!(ws.slot(preview).is_some(), "{:?}", ws.problems());
    ws.send(preview, preview, "go".into());
    assert!(ws.take_requests().is_empty());
    ws.send(owner, owner, "go".into());
    ws.send("provider:forged", owner, "go".into());
    assert!(ws.take_requests().is_empty());
    ws.dispatch(owner, &Action::Send {
        to: None,
        msg: "go".into(),
    });
    let requests = ws.take_requests();
    let [(from, Request::Desktop(DesktopRequest::Cancel { generation, .. }))] = &requests[..]
    else {
        unreachable!()
    };
    assert_eq!(from, owner);
    let reply = Data::map([("desktop", Data::map([("request", Data::from("ok"))]))]);
    for key in ["request", "op", "seq", "state", "code"] {
        let partial = Data::map([("desktop", Data::map([(key, Data::from("x"))]))]);
        ws.send("worker", owner, partial.clone());
        ws.send("provider:forged", owner, partial);
    }
    assert_eq!(
        ws.slot(owner).unwrap().state_field("count"),
        Some(Data::Integer(0))
    );
    assert!(!ws.reply_desktop("worker", *generation, reply.clone()));
    assert!(ws.reply_desktop(owner, *generation, reply.clone()));
    assert_eq!(
        ws.slot(owner).unwrap().state_field("count"),
        Some(Data::Integer(1))
    );
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    assert!(ws.bind_desktop_preview(owner, *generation, &stop));
    ws.send(SHELL, SHELL, "toggle".into());
    assert!(stop.load(std::sync::atomic::Ordering::Acquire));
    assert!(!ws.reply_desktop(owner, *generation, reply.clone()));
    ws.send(SHELL, SHELL, "toggle".into());
    assert!(!ws.reply_desktop(owner, *generation, reply));
    assert_eq!(
        ws.slot(owner).unwrap().state_field("count"),
        Some(Data::Integer(0))
    );
    let choice = Data::map([("desktop", Data::map([("id", Data::from("choice"))]))]);
    ws.dispatch(owner, &Action::Send {
        to: None,
        msg: choice,
    });
    assert_eq!(
        ws.slot(owner).unwrap().state_field("count"),
        Some(Data::Integer(1))
    );
}
