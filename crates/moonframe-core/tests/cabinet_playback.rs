//! Drive Cabinet with a synthetic filesystem projection and private desktop updates.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{
        Action, ActionPermission, ActionScope, AppLayer, Data, DesktopRequest, Request, Roots,
        SHELL, SemanticAction, Workspace,
    },
    std::path::Path,
};

fn cabinet() -> (tempfile::TempDir, Workspace) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let profile = tempfile::tempdir().unwrap();
    let roots = Roots::profile(
        root.join("app"),
        [],
        Some(AppLayer {
            path: root.join("examples/cabinet"),
            keep: Vec::new(),
        }),
        None,
        profile.path().to_owned(),
    );
    let mut ws = Workspace::open_for_window(roots, false, None, Default::default());
    let lua = mlua::Lua::new();
    let fs = lua
        .load(
            r#"return {
        path="/samples", home="/samples",
        directories={ ["/samples"]={ revision=42, total=2, entries={
            {name="Demo.WAV", path="/samples/Demo.WAV", id="abc", dir=false},
            {name="Notes.txt", path="/samples/Notes.txt", id="def", dir=false},
        } } }
    }"#,
        )
        .eval()
        .unwrap();
    ws.set_host("fs", Data::read(&fs).unwrap());
    ws.send(
        "browser",
        "browser",
        Data::map([
            ("pick", Data::from("/samples/Demo.WAV")),
            ("index", Data::Integer(1)),
        ]),
    );
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.take_outbox();
    (profile, ws)
}

fn desktop(ws: &mut Workspace) -> Vec<DesktopRequest> {
    ws.take_requests()
        .into_iter()
        .filter_map(|(owner, request)| {
            if let Request::Desktop(req) = request {
                assert_eq!(owner, "browser");
                return Some(req);
            }
            None
        })
        .collect()
}

fn action(name: &str) -> Data {
    Data::map([("action", Data::from(name)), ("id", "selection".into())])
}

fn click(ws: &mut Workspace, owner: &str, name: &str) {
    ws.dispatch(owner, &Action::Send {
        to: None,
        msg: action(name),
    });
}

fn progress(ws: &mut Workspace, request: &str, seq: &str, state: &str) {
    let generation = ws.desktop_generation("browser").unwrap();
    let data = Data::map([
        ("request", Data::from(request)),
        ("op", "op1".into()),
        ("seq", seq.into()),
        ("state", state.into()),
    ]);
    assert!(ws.reply_desktop("browser", generation, Data::map([("desktop", data)])));
}

#[test]
fn cabinet_without_player_retains_file_open() {
    let (_dir, mut ws) = cabinet();
    click(&mut ws, "browser", "desktop.play");
    assert!(desktop(&mut ws).is_empty());
    ws.send("browser", "browser", "open-selected".into());
    assert!(
        ws.take_outbox()
            .iter()
            .any(|(provider, _, msg)| provider == "fs"
                && msg.get("open") == Some(&Data::from("/samples/Demo.WAV")))
    );
}

#[test]
fn cabinet_shares_one_selection_command_and_rejects_late_progress() {
    let (_dir, mut ws) = cabinet();
    ws.set_desktop(true, &["playback"]);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.send("provider:fake", "browser", action("desktop.play"));
    ws.send("sidebar", SHELL, action("desktop.play"));
    ws.dispatch("sidebar", &Action::Send {
        to: Some("browser".into()),
        msg: action("desktop.play"),
    });
    assert!(desktop(&mut ws).is_empty());
    assert_eq!(
        ws.slot("browser").unwrap().state_field("playing"),
        Some(Data::Nil)
    );
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Operate,
    };
    let target = SemanticAction {
        action: "desktop.play".into(),
        id: "selection".into(),
    };
    let rev = ws.view_actions("browser", scope).unwrap().revision;
    ws.invoke_action("browser", scope, &target, &rev).unwrap();
    click(&mut ws, SHELL, "desktop.play");
    let requests = desktop(&mut ws);
    let [
        DesktopRequest::Choose {
            ticket,
            command,
            request,
            ..
        },
    ] = &requests[..]
    else {
        unreachable!()
    };
    assert_eq!(ticket, "42.1.abc");
    assert_eq!(command, "audio.play-object");
    progress(&mut ws, request, "10", "running");
    progress(&mut ws, request, "9", "completed");
    progress(&mut ws, "wrong", "11", "failed");
    click(&mut ws, "browser", "desktop.cancel");
    click(&mut ws, "browser", "desktop.cancel");
    assert!(
        matches!(&desktop(&mut ws)[..], [DesktopRequest::Cancel { op, request: original, .. }] if op == "op1" && original == request)
    );
    progress(&mut ws, request, "12", "cancelled");
    click(&mut ws, SHELL, "desktop.play");
    assert!(
        matches!(&desktop(&mut ws)[..], [DesktopRequest::Choose { request: next, .. }] if next != request)
    );
    ws.set_desktop(false, &[]);
    ws.set_desktop(true, &["playback"]);
    ws.send("browser", "browser", "move-down".into());
    click(&mut ws, "browser", "desktop.play");
    assert!(desktop(&mut ws).is_empty());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}
