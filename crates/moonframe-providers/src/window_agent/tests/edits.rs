//! Real inbox with an approved host edit. Only the client knows the tickets.
use {
    crate::window_agent::{AgentClient, EditPermission, WindowAgent, tests::inbox},
    moonframe_core::{CaptureGrant, Data, Workspace},
    serde_json::{Value, json},
    std::{sync::Arc, time::Instant},
};

const SOURCE: &str =
    include_str!("../../../../moonframe-app/examples/window_agent/mods/inbox/main.luau");
const DRAFT: &str = "Can we move our call to 2?";

fn session(
    ws: &mut Workspace,
    grant: CaptureGrant<'_>,
    permission: EditPermission,
) -> (WindowAgent, AgentClient) {
    let (agent, client) = WindowAgent::new(grant);
    let mut agent = agent.with_edit(SOURCE, SOURCE.replace(DRAFT, "Unsent message"), permission);
    agent.install(ws, Arc::new(|| {}));
    ws.finish_capture_pick(|_| Some(grant.owner.into()));
    (agent, client)
}

fn ask(ws: &mut Workspace, agent: &mut WindowAgent, client: &AgentClient, input: Value) -> Value {
    let reply = client.submit(input).unwrap();
    let changed = agent.drain_live(ws);
    let answer = reply.try_recv().unwrap();
    assert_eq!(
        changed,
        answer["applied"] == true || answer["undone"] == true || answer["recovered"] == true
    );
    for secret in [
        DRAFT,
        "Unsent message",
        "Kai Chen",
        "inbox",
        "conversation-list",
    ] {
        assert!(!answer.to_string().contains(secret));
    }
    answer
}

fn ticket(answer: Value) -> String {
    answer["revision"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"))
        .to_owned()
}

#[test]
fn readonly_and_preview_capabilities_cannot_be_upgraded_by_requests() {
    let (mut ws, grant) = inbox();
    let token = ws.component_revision(grant.owner, grant).unwrap();
    let (mut agent, client) = WindowAgent::new(grant);
    agent.install(&mut ws, Arc::new(|| {}));
    ws.finish_capture_pick(|_| Some(grant.owner.into()));
    let preview = json!({"method":"preview","revision":token});
    assert!(
        ask(&mut ws, &mut agent, &client, preview.clone())
            .get("error")
            .is_some()
    );
    let (mut agent, client) = session(&mut ws, grant, EditPermission::Preview);
    let mut send = |msg| ask(&mut ws, &mut agent, &client, msg);
    let desc = send(json!({"method":"describe"}));
    assert_eq!(desc["permission"], "preview");
    assert!(!desc.to_string().contains("apply"));
    for field in ["path", "source", "owner", "permission"] {
        assert_eq!(
            send(json!({"method":"preview",(field):"private"}))["error"]["code"],
            "invalid_request"
        );
    }
    let id = ticket(send(preview.clone()));
    assert_ne!(id, token);
    assert_eq!(send(preview)["error"]["code"], "stale");
    for op in ["apply", "undo"] {
        assert_eq!(
            send(json!({"method":op,"revision":id}))["error"]["code"],
            "denied"
        );
    }
    assert_eq!(
        send(json!({"method":"release","revision":token})),
        json!({"released":true})
    );
    assert_eq!(ws.component_revision(grant.owner, grant).unwrap(), token);
}

#[test]
fn tickets_are_ordered_and_a_live_change_invalidates_apply_or_undo() {
    for apply in [false, true] {
        let (mut ws, grant) = inbox();
        let token = ws.component_revision(grant.owner, grant).unwrap();
        let (mut agent, client) = session(&mut ws, grant, EditPermission::ApplyAndUndo);
        let mut send = |msg| ask(&mut ws, &mut agent, &client, msg);
        assert_eq!(
            send(json!({"method":"apply","revision":token}))["error"]["code"],
            "stale"
        );
        let id = ticket(send(json!({"method":"preview","revision":token})));
        assert_eq!(
            send(json!({"method":"apply","revision":token}))["error"]["code"],
            "stale"
        );
        let mut next = json!({"method":"apply","revision":id});
        if apply {
            let installed = ticket(send(next.clone()));
            assert_eq!(send(next)["error"]["code"], "stale");
            next = json!({"method":"undo","revision":installed});
        }
        ws.send("inbox", "inbox", Data::map([("select", Data::from("3"))]));
        let latest = ws.component_revision(grant.owner, grant).unwrap();
        assert_eq!(
            ask(&mut ws, &mut agent, &client, next)["error"]["code"],
            "stale"
        );
        drop(client);
        assert!(!agent.drain_live(&mut ws));
        assert_eq!(ws.component_revision(grant.owner, grant).unwrap(), latest);
        assert_eq!(
            ws.slot(grant.owner)
                .unwrap()
                .state()
                .unwrap()
                .unwrap()
                .get("selected"),
            Some(&Data::from("3"))
        );
    }
}

#[test]
fn release_disconnect_and_close_revert_a_current_edit() {
    for end in ["release", "drop", "close"] {
        let (mut ws, grant) = inbox();
        let token = ws.component_revision(grant.owner, grant).unwrap();
        let saved = ws.capture_component(grant.owner, &token, grant).unwrap();
        let (mut agent, client) = session(&mut ws, grant, EditPermission::ApplyAndUndo);
        let id = ticket(ask(
            &mut ws,
            &mut agent,
            &client,
            json!({"method":"preview","revision":token}),
        ));
        let applied = ask(
            &mut ws,
            &mut agent,
            &client,
            json!({"method":"apply","revision":id}),
        );
        assert_eq!(applied["applied"], true);
        assert!(!saved.matches_live(&ws, grant).unwrap());
        match end {
            "release" => assert_eq!(
                ask(
                    &mut ws,
                    &mut agent,
                    &client,
                    json!({"method":"release","revision":token})
                ),
                json!({"released":true,"undone":true})
            ),
            "drop" => {
                drop(client);
                assert!(agent.drain_live(&mut ws));
                assert!(!agent.drain_live(&mut ws));
            },
            _ => assert!(agent.close(&mut ws)),
        }
        assert!(saved.matches_live(&ws, grant).unwrap());
        assert_ne!(ws.component_revision(grant.owner, grant).unwrap(), token);
    }
}

#[test]
fn inbox_transaction_cost() {
    let (mut ws, grant) = inbox();
    let mut samples = Vec::new();
    for _ in 0..36 {
        let token = ws.component_revision(grant.owner, grant).unwrap();
        let (mut agent, client) = session(&mut ws, grant, EditPermission::ApplyAndUndo);
        let mut revision = token.clone();
        let mut times = Vec::new();
        for (op, key) in [
            ("preview", "previewed"),
            ("apply", "applied"),
            ("undo", "undone"),
        ] {
            let rx = client
                .submit(json!({"method":op,"revision":revision}))
                .unwrap();
            let start = Instant::now();
            let changed = agent.drain_live(&mut ws);
            times.push(start.elapsed().as_nanos());
            let answer = rx.try_recv().unwrap();
            assert_eq!(answer[key], true, "{op} {answer}");
            assert_eq!(changed, op != "preview");
            revision = ticket(answer);
            let verdict = ask(
                &mut ws,
                &mut agent,
                &client,
                json!({"method":"verify","revision":token}),
            );
            assert_eq!(verdict["current"], op == "preview");
            assert_eq!(verdict["matches"], op != "apply");
        }
        assert_eq!(revision, ws.component_revision(grant.owner, grant).unwrap());
        samples.push(times);
    }
    for (i, t) in samples.iter().skip(4).enumerate() {
        println!("edit,{i},{},{},{}", t[0], t[1], t[2]);
    }
}

#[test]
fn recovering_a_new_selection_requires_a_fresh_single_use_preview() {
    let (mut ws, grant) = inbox();
    let (mut agent, client) = session(&mut ws, grant, EditPermission::ApplyUndoAndRecover);
    let send = |ws: &mut Workspace, agent: &mut WindowAgent, method: &str, token: &str| {
        ask(
            ws,
            agent,
            &client,
            json!({"method":method,"revision":token}),
        )
    };
    let capture = ws.component_revision(grant.owner, grant).unwrap();
    let preview = ticket(send(&mut ws, &mut agent, "preview", &capture));
    let applied = ticket(send(&mut ws, &mut agent, "apply", &preview));
    let stale = json!({"error":{"code":"stale"}});
    assert_eq!(
        send(&mut ws, &mut agent, "preview_recovery", &applied),
        stale
    );
    let select = |ws: &mut Workspace, id: &str| {
        ws.send("inbox", "inbox", Data::map([("select", Data::from(id))]));
    };
    select(&mut ws, "3");
    assert_eq!(send(&mut ws, &mut agent, "undo", &applied), stale);
    assert_eq!(send(&mut ws, &mut agent, "recover", &applied), stale);
    let first = ticket(send(&mut ws, &mut agent, "preview_recovery", &applied));
    assert_eq!(send(&mut ws, &mut agent, "recover", &preview), stale);
    select(&mut ws, "4");
    let latest = ws.component_revision(grant.owner, grant).unwrap();
    assert_eq!(send(&mut ws, &mut agent, "recover", &first), stale);
    assert_eq!(ws.component_revision(grant.owner, grant).unwrap(), latest);
    let second = ticket(send(&mut ws, &mut agent, "preview_recovery", &applied));
    assert_ne!(first, second);
    assert_eq!(send(&mut ws, &mut agent, "recover", &first), stale);
    let recovered = send(&mut ws, &mut agent, "recover", &second);
    assert_eq!(recovered["recovered"], true);
    assert_eq!(
        recovered["revision"],
        ws.component_revision(grant.owner, grant).unwrap()
    );
    assert_eq!(send(&mut ws, &mut agent, "recover", &second), stale);
    assert_eq!(
        ws.slot(grant.owner)
            .unwrap()
            .state()
            .unwrap()
            .unwrap()
            .get("selected"),
        Some(&Data::from("4"))
    );
    let text = ws
        .drawn_text(&moonframe_core::TextOf::Mod(grant.owner.into()))
        .unwrap();
    assert!(text.contains(DRAFT));
    assert!(!text.contains("Unsent message"));
}

#[test]
fn permission_for_one_kind_of_edit_never_grants_another() {
    let (mut ws, grant) = inbox();
    let token = ws.component_revision(grant.owner, grant).unwrap();
    let (mut agent, client) = session(&mut ws, grant, EditPermission::ApplyAndUndo);
    let desc = ask(&mut ws, &mut agent, &client, json!({"method":"describe"}));
    assert!(!desc.to_string().contains("recover"));
    for method in ["preview_recovery", "recover"] {
        assert_eq!(
            ask(
                &mut ws,
                &mut agent,
                &client,
                json!({"method":method,"revision":token})
            ),
            json!({"error":{"code":"denied"}})
        );
    }
    let candidate = SOURCE.replace("small", "large").replace("muted", "accent");
    for presentation in [false, true] {
        let (agent, client) = WindowAgent::new(grant);
        let mut agent = if presentation {
            agent.with_presentation_edit(SOURCE, &candidate, EditPermission::Preview)
        } else {
            agent.with_edit(SOURCE, &candidate, EditPermission::ApplyUndoAndRecover)
        };
        agent.install(&mut ws, Arc::new(|| {}));
        ws.finish_capture_pick(|_| Some(grant.owner.into()));
        let mut send = |msg| ask(&mut ws, &mut agent, &client, msg);
        assert_eq!(
            send(json!({"method":"describe"}))["presentation"] == true,
            presentation
        );
        let reply = send(json!({"method":"preview","revision":token}));
        if presentation {
            assert_eq!(reply["changed_layout"], 1);
            assert_eq!(reply["changed_styles"], 1);
            assert_eq!(reply["changed_texts"], 0);
            assert_eq!(
                send(json!({"method":"apply","revision":ticket(reply)}))["error"]["code"],
                "denied"
            );
        } else {
            assert_eq!(reply["error"]["code"], "unsupported");
        }
        assert_eq!(ws.component_revision(grant.owner, grant).unwrap(), token);
    }
}
