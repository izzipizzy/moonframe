//! Disposable local host for the independent client experiment. The harness
//! owns both picks. Only public requests and responses cross the pipe.
use {
    crate::{
        open,
        palette_review::{Host, site},
    },
    moonframe_core::{Data, SHELL, TextOf},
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
    let mut lines = io::stdin().lock().lines();
    for undo in [false, true] {
        let (mut agent, client) = host.arm();
        agent.install(&mut ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(site::OWNER).unwrap();
        ws.finish_capture_pick_with_action(|_| {
            Some((site::OWNER.into(), Some((revision, site::target()))))
        });
        let mut published = false;
        for n in 0..=12 {
            let line = lines.next().expect("client disconnected").unwrap();
            if line == "end" {
                break;
            }
            assert!(n < 12, "request budget exceeded");
            let input: Value = serde_json::from_str(&line).unwrap();
            let reply = match client.submit(input) {
                Ok(rx) => {
                    assert!(!agent.drain_live(&mut ws));
                    rx.try_recv().unwrap()
                },
                Err(code) => json!({"error":{"code":code}}),
            };
            println!("reply {reply}");
            io::stdout().flush().unwrap();
            if reply["proposed"] == true {
                assert!(!published);
                host.publish(root.path(), &mut ws, undo, |_, _| {});
                ws.reload();
                let _loaded = host.loaded(&ws);
                published = true;
            }
        }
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
