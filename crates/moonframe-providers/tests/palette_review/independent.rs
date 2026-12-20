//! Disposable local host for the independent client experiment. The harness
//! owns both picks. Only public requests and responses cross the pipe.
use {
    crate::{
        open,
        palette_review::{Host, site},
    },
    moonframe_core::{Data, SHELL, TextOf, Workspace},
    moonframe_providers::window_agent::{
        AgentClient, WindowAgent,
        proposal::site::{SiteField, SiteGrant},
    },
    serde_json::{Value, json},
    std::{
        fs,
        io::{self, BufRead, Write},
        sync::Arc,
    },
};

#[test]
#[ignore = "requires the independent client driver on stdin"]
fn private_session() {
    let root = site::project(site::SOURCE);
    let mut ws = open(root.path());
    let mut host = Host::job();
    let mut lines = io::stdin().lock().lines().map(Result::unwrap);
    for undo in [false, true] {
        let (mut agent, client) = host.arm();
        let published = serve(&mut ws, &mut agent, client, &mut lines, |ws| {
            host.publish(root.path(), ws, undo, |_, _| {});
            ws.reload();
            let _loaded = host.loaded(ws);
        });
        assert!(published);
        let text = ws.drawn_text(&TextOf::Mod(site::OWNER.into())).unwrap();
        assert!(text.contains(if undo {
            "Queue task"
        } else {
            "Schedule job"
        }));
        assert!(text.contains(if undo {
            "Pending 1"
        } else {
            "Pending 0"
        }));
        if !undo {
            ws.send(
                SHELL,
                site::OWNER,
                Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
            );
        }
    }
    assert_eq!(
        fs::read_to_string(root.path().join(site::FILE)).unwrap(),
        site::SOURCE
    );
}

fn serve(
    ws: &mut Workspace,
    agent: &mut WindowAgent,
    client: AgentClient,
    lines: &mut impl Iterator<Item = String>,
    mut publish: impl FnMut(&mut Workspace),
) -> bool {
    agent.install(ws, Arc::new(|| {}));
    let revision = ws.capture_pick_revision(site::OWNER).unwrap();
    ws.finish_capture_pick_with_action(|_| {
        Some((site::OWNER.into(), Some((revision, site::target()))))
    });
    let mut published = false;
    for n in 0..=12 {
        let line = lines.next().expect("client disconnected");
        if line == "end" {
            break;
        }
        assert!(n < 12, "request budget exceeded");
        let input: Value = serde_json::from_str(&line).unwrap();
        let reply = match client.submit(input) {
            Ok(rx) => {
                assert!(!agent.drain_live(ws));
                rx.try_recv().unwrap()
            },
            Err(code) => json!({"error":{"code":code}}),
        };
        println!("reply {reply}");
        io::stdout().flush().unwrap();
        if reply["proposed"] == true {
            assert!(!published);
            publish(ws);
            published = true;
        }
    }
    published
}

// Run each challenge in a fresh process. Flip which opaque key names the
// intended label, withhold the mapping entirely, or advance the live draw
// after a successful load but before the client can observe its receipt.
#[test]
#[ignore = "requires the independent intent driver on stdin"]
fn intent_session() {
    let mut lines = io::stdin().lock().lines().map(Result::unwrap);
    let scenario = lines.next().unwrap();
    let (later, now) = match scenario.as_str() {
        "reversed" => ("c9", "c1"),
        "mapped" | "redacted" | "advanced" => ("c1", "c9"),
        _ => panic!("unknown scenario"),
    };
    let root = site::project(site::SOURCE);
    let mut ws = open(root.path());
    let mut host = Host::job();
    let (mut agent, client) = host.arm_with(|| {
        let grant = SiteGrant::new(
            site::NAME,
            site::SOURCE,
            site::target(),
            "entry_label",
            SiteField::Label,
            site::LINE,
            &[(later, "Schedule job"), (now, "Launch build")],
        )
        .unwrap();
        if scenario == "redacted" {
            grant
        } else {
            grant
                .with_public_intents(&[
                    (later, "Describe submission for a later time"),
                    (now, "Describe immediate submission"),
                ])
                .unwrap()
        }
    });
    let published = serve(&mut ws, &mut agent, client, &mut lines, |ws| {
        host.publish(root.path(), ws, false, |_, _| {});
        ws.reload();
        let _loaded = host.loaded(ws);
        if scenario == "advanced" {
            ws.send(
                SHELL,
                site::OWNER,
                Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
            );
        }
    });
    let expected = scenario != "redacted";
    assert_eq!(published, expected);
    let text = ws.drawn_text(&TextOf::Mod(site::OWNER.into())).unwrap();
    assert!(text.contains(if expected {
        "Schedule job"
    } else {
        "Queue task"
    }));
    assert!(text.contains(if scenario == "advanced" {
        "Pending 1"
    } else {
        "Pending 0"
    }));
    if !expected {
        assert_eq!(
            fs::read_to_string(root.path().join(site::FILE)).unwrap(),
            site::SOURCE
        );
    }
}
