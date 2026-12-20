//! Exercise the public offer over the real private client. Source, candidate
//! and rendered label are visible only to the reviewing host.
use {
    crate::{
        source_files::{CommitError, commit_reviewed},
        window_agent::{
            SiteMode,
            proposal::site::{SiteField, SiteGrant, SiteUndo, WrittenSite},
            tests::{
                REVIEWED_WRITES, assert_unwritten,
                site::{
                    PEERS, Session,
                    fixture::{FILE, LINE, NAME, OWNER, SOURCE, project, target},
                },
            },
        },
    },
    moonframe_core::{CaptureError, Data, Workspace},
    serde_json::{Value, json},
    std::{fs, path::Path, time::Duration},
};

const LATER: &str = "Describe submitting for a later time";
const NOW: &str = "Describe starting immediately";
const INTENTS: &[(&str, &str)] = &[("k7", LATER), ("k2", NOW)];

fn grant() -> SiteGrant {
    SiteGrant::new(
        NAME,
        SOURCE,
        target(),
        "submit_label",
        SiteField::Label,
        LINE,
        &[("k2", "Launch build"), ("k7", "Schedule job")],
    )
    .unwrap()
}

fn session(ws: &mut Workspace) -> Session {
    Session::open(
        ws,
        SiteMode::Apply(grant().with_public_intents(INTENTS).unwrap()),
        true,
    )
}

fn propose(session: &mut Session, ws: &mut Workspace, key: &str) -> Value {
    let mut request = session.proposal();
    request["change"] = json!(key);
    eprintln!("intent-request {request}");
    let ack = session.ask(ws, request);
    assert_eq!(ack["proposed"], true);
    assert!(ack.get("confirmation").is_none());
    let read = json!({"method":"outcome", "revision":ack["revision"], "proposal":ack["proposal"]});
    let queued = session.ask(ws, read.clone());
    assert_eq!(queued["state"], "queued");
    assert!(queued.get("confirmation").is_none());
    read
}

fn publish(
    client: &Session,
    ws: &Workspace,
    root: &Path,
    expected: &str,
) -> Option<(WrittenSite, SiteUndo)> {
    let edit = client.queue.try_recv().unwrap();
    let captures = edit.capture(ws, PEERS).unwrap();
    let (pending, job) = captures.prepare(ws).unwrap();
    let checked = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    let file = root.join(FILE);
    let (patch, undo) = pending
        .finish(checked)
        .unwrap()
        .approve(ws, &fs::read_to_string(&file).unwrap())
        .unwrap();
    let write = commit_reviewed(
        root.canonicalize().unwrap(),
        &format!("component:{NAME}"),
        patch,
        || {},
    )
    .unwrap();
    let result = write.recv_timeout(Duration::from_secs(5)).unwrap();
    if !REVIEWED_WRITES {
        assert_eq!(result, Err(CommitError::Unsupported));
        assert_eq!(fs::read_to_string(&file).unwrap(), SOURCE);
        return None;
    }
    assert_eq!(result, Ok(()));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        SOURCE.replace("Queue task", expected)
    );
    let written = edit.written().unwrap();
    Some((written, undo.unwrap()))
}

#[test]
fn another_authorized_choice_loaded_instead_cannot_confirm_this_proposal() {
    let root = project(SOURCE);
    let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
    let mut client = session(&mut ws);
    let read = propose(&mut client, &mut ws, "k7");
    let Some((written, _)) = publish(&client, &ws, root.path(), "Schedule job") else {
        assert_unwritten(&client.ask(&mut ws, read));
        return;
    };
    fs::write(
        root.path().join(FILE),
        SOURCE.replace("Queue task", "Launch build"),
    )
    .unwrap();
    ws.reload();
    assert_eq!(written.loaded(&ws, PEERS).err(), Some(CaptureError::Stale));
    let displaced = client.ask(&mut ws, read);
    assert_eq!(displaced["state"], "superseded");
    assert_eq!(displaced["written"], true);
    assert!(displaced["loaded_revision"].is_null());
    assert!(displaced.get("confirmation").is_none());
}

#[test]
fn only_current_verified_load_confirms_the_selected_public_mapping() {
    for (intent, expected) in [(LATER, "Schedule job"), (NOW, "Launch build")] {
        let root = project(SOURCE);
        let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
        let mut client = session(&mut ws);
        let description = client.ask(&mut ws, json!({"method":"describe"}));
        let site = &description["edit_site"];
        assert_eq!(site["intents"], json!({"k2":NOW,"k7":LATER}));
        assert_eq!(site["choices"], json!(["k2", "k7"]));
        assert!(description["outcome"]["confirmation"].is_string());
        let (key, _) = site["intents"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, v)| *v == intent)
            .unwrap();
        let read = propose(&mut client, &mut ws, key);
        let Some((written, undo)) = publish(&client, &ws, root.path(), expected) else {
            assert_unwritten(&client.ask(&mut ws, read));
            continue;
        };
        let result = client.ask(&mut ws, read.clone());
        assert_eq!(result["state"], "written");
        assert!(result.get("confirmation").is_none());
        ws.reload();
        let _loaded = written.loaded(&ws, PEERS).unwrap();
        for field in ["revision", "proposal"] {
            let mut wrong = read.clone();
            wrong[field] = json!("foreign");
            assert_eq!(
                client.ask(&mut ws, wrong),
                json!({"error":{"code":"stale"}})
            );
        }
        let loaded = client.ask(&mut ws, read.clone());
        let snapshot = client.ask(
            &mut ws,
            json!({"method":"query","owner":OWNER,"action":"jobs.submit","id":"build"}),
        );
        assert_ne!(snapshot["revision"], read["revision"]);
        assert_eq!(
            loaded,
            json!({
                "proposal":read["proposal"], "revision":read["revision"], "state":"loaded",
                "written":true, "loaded_revision":snapshot["revision"], "draw":"unobserved",
                "presentation":"unsupported",
                "confirmation":{"site":site["site"],"change":key,"intent":intent}
            })
        );
        let mut fresh = Session::open(&mut ws, SiteMode::Undo(undo), true);
        let description = fresh.ask(&mut ws, json!({"method":"describe"}));
        assert!(description["edit_site"].get("intents").is_none());
        assert!(description["outcome"].get("confirmation").is_none());
        assert_eq!(
            fresh.ask(&mut ws, read.clone()),
            json!({"error":{"code":"stale"}})
        );
        ws.send(
            OWNER,
            OWNER,
            Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
        );
        assert_eq!(client.ask(&mut ws, read), json!({"error":{"code":"stale"}}));
    }
}

#[test]
fn no_implicit_or_client_supplied_intent_and_no_confirmation_on_refusal() {
    let root = project(SOURCE);
    let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
    for (site, inspect) in [
        (grant(), true),
        (grant().with_public_intents(INTENTS).unwrap(), false),
    ] {
        let mut client = Session::open(&mut ws, SiteMode::Apply(site), inspect);
        let describe = client.ask(&mut ws, json!({"method":"describe"}));
        assert_eq!(describe.get("edit_site").is_some(), inspect);
        assert!(describe["edit_site"].get("intents").is_none());
        assert!(describe["outcome"].get("confirmation").is_none());
    }
    let mut client = session(&mut ws);
    let mut request = client.proposal();
    request["change"] = json!("k7");
    for field in ["intent", "intents", "confirmation", "grant"] {
        let mut forged = request.clone();
        forged[field] = json!(NOW);
        assert_eq!(client.client.submit(forged).unwrap_err(), "invalid_request");
    }
    request["change"] = json!(LATER);
    assert_eq!(client.ask(&mut ws, request)["error"]["code"], "unsupported");
    let read = propose(&mut client, &mut ws, "k7");
    let mut forged = read.clone();
    forged["confirmation"] = json!(true);
    assert_eq!(client.client.submit(forged).unwrap_err(), "invalid_request");
    drop(client.queue.try_recv().unwrap());
    let denied = client.ask(&mut ws, read);
    assert_eq!(denied["state"], "denied");
    assert!(denied.get("confirmation").is_none());
    assert_eq!(fs::read_to_string(root.path().join(FILE)).unwrap(), SOURCE);
}

#[test]
fn public_descriptions_are_bounded_distinct_and_exclude_private_values() {
    for invalid in [
        "",
        "  ",
        "123",
        "a\nb",
        "a\\b",
        "a\u{202e}b",
        "Queue task",
        "Use SCHEDULE JOB",
        "Launch build",
        &"a".repeat(97),
    ] {
        assert!(
            grant()
                .with_public_intents(&[("k2", invalid), ("k7", LATER)])
                .is_err()
        );
    }
    for invalid in [
        &[("k2", NOW)][..],
        &[("k2", NOW), ("k2", LATER)],
        &[("k2", NOW), ("k9", LATER)],
        &[("k2", NOW), ("k7", "describe starting immediately")],
    ] {
        assert_eq!(
            grant().with_public_intents(invalid).err(),
            Some(CaptureError::Unsupported)
        );
    }
    let aliases = SiteGrant::new(
        NAME,
        SOURCE,
        target(),
        "submit_label",
        SiteField::Label,
        LINE,
        &[("k2", "Schedule job"), ("k7", "Schedule job")],
    )
    .unwrap();
    assert!(aliases.with_public_intents(INTENTS).is_err());
}
