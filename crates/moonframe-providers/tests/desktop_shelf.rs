//! End-to-end host bridge test mounting the real `examples/desktop-shelf` Luau
//! profile and real `examples/player` command declaration against
//! `DesktopShelfHost` with independent owners, two eligible players, and an
//! unprivileged foreign export consumer.
#![cfg(feature = "desktop")]
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{AppLayer, Data, Roots, SHELL, Workspace},
    moonframe_desktop::{
        AdmittedInput, AppDirectory, AppId, AppIdentity, AppPolicy, BytesSource, CommandHandler,
        CommandId, Description, Error, ExportRegistry, ExportedPayload, HostId, ObjectRef,
        ProviderId, Registry, Reporter, Resolution, ResolvedObject, Revision, Shelf, ShelfOwner,
    },
    moonframe_providers::{
        Event, Handle, Native,
        desktop::shelf::{DesktopShelfHost, descriptor_from_workspace},
    },
    std::{
        collections::BTreeMap,
        io::Read,
        path::Path,
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        time::{Duration, Instant},
    },
};

const SILENT_WAV: &[u8] = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x02\0\0\0\x80\x80";

#[derive(Default)]
struct SpyPlayer {
    plays: AtomicUsize,
}

impl CommandHandler for SpyPlayer {
    fn start(&self, input: AdmittedInput, reporter: Reporter) -> Result<(), Error> {
        let mut bytes = Vec::new();
        input
            .open()?
            .read_to_end(&mut bytes)
            .map_err(|_| Error::Denied)?;
        assert_eq!(bytes, SILENT_WAV);
        self.plays.fetch_add(1, Ordering::Relaxed);
        assert!(reporter.running());
        assert!(reporter.complete());
        Ok(())
    }
}

struct TestOwner {
    label: String,
    rev: Mutex<u64>,
}

impl ShelfOwner for TestOwner {
    fn resolve(&self, staged: &ObjectRef) -> Result<Resolution, Error> {
        let rev = *self.rev.lock().unwrap();
        if staged.revision.as_str() != rev.to_string() {
            return Ok(Resolution::Expired);
        }
        Ok(Resolution::Ready(ResolvedObject {
            object: staged.clone(),
            description: Description::wav(self.label.clone()),
            source: Arc::new(BytesSource::wav(self.label.clone(), SILENT_WAV.to_vec())?),
        }))
    }

    fn relink(&self, staged: &ObjectRef, _: Option<&ObjectRef>) -> Result<ResolvedObject, Error> {
        let rev = *self.rev.lock().unwrap();
        let mut next = staged.clone();
        next.revision = Revision::new(rev.to_string())?;
        Ok(ResolvedObject {
            object: next,
            description: Description::wav(self.label.clone()),
            source: Arc::new(BytesSource::wav(self.label.clone(), SILENT_WAV.to_vec())?),
        })
    }
}

fn open_shelf_ui() -> Workspace {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let roots = Roots::bundled(root.join("app"), vec![], AppLayer {
        path: root.join("examples/desktop-shelf"),
        keep: vec![],
    });
    let ws = Workspace::open_with(roots, false, None);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws
}

fn drive_provider(
    ws: &mut Workspace,
    provider: &mut dyn Native,
    handle: &Handle,
    events: &Arc<Mutex<Vec<Event>>>,
) {
    let outbox = ws.take_outbox();
    for (target, from, msg) in outbox {
        if target == "desktop_shelf" {
            provider.receive(handle, &from, msg);
        }
    }
    let drained: Vec<Event> = events.lock().unwrap().drain(..).collect();
    for event in drained {
        match event {
            Event::Published {
                provider: name,
                data,
                ..
            } => {
                ws.set_host(&name, data);
            },
            Event::Sent { to, msg, .. } => {
                ws.send("desktop_shelf", &to, msg);
            },
            _ => {},
        }
    }
}

#[test]
fn desktop_shelf_ui_exercises_choice_relink_revoke_and_foreign_export() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // Standalone UI loads cleanly without the opted-in host provider.
    let mut ws = open_shelf_ui();
    assert!(ws.problems().is_empty());

    // Build real AppDescriptors from examples/player's Luau desktop.commands declaration.
    let player_ws = Workspace::open(root.join("examples/player"), false);
    assert!(
        player_ws.problems().is_empty(),
        "{:?}",
        player_ws.problems()
    );
    let desc_a = descriptor_from_workspace(
        AppId::new("player.primary").unwrap(),
        "Primary Player",
        &player_ws,
    )
    .unwrap();
    let desc_b = descriptor_from_workspace(
        AppId::new("player.monitor").unwrap(),
        "Monitor Player",
        &player_ws,
    )
    .unwrap();

    let clock = Arc::new(Mutex::new(Instant::now()));
    let now = clock.clone();
    let registry = Registry::new();
    let directory = AppDirectory::new(registry, AppPolicy::trusted_children());
    let shelf = Shelf::with_clock(Arc::new(move || *now.lock().unwrap()));

    let spy_a = Arc::new(SpyPlayer::default());
    let spy_b = Arc::new(SpyPlayer::default());
    let cmd = CommandId::new("audio.play-object").unwrap();
    let mut ha: BTreeMap<CommandId, Arc<dyn CommandHandler>> = BTreeMap::new();
    ha.insert(cmd.clone(), spy_a.clone());
    let mut hb: BTreeMap<CommandId, Arc<dyn CommandHandler>> = BTreeMap::new();
    hb.insert(cmd, spy_b.clone());

    let _lease_a = directory
        .register("inst-a", AppIdentity::TrustedChild, desc_a, ha)
        .unwrap();
    let _lease_b = directory
        .register("inst-b", AppIdentity::TrustedChild, desc_b, hb)
        .unwrap();

    // Register two independent owners and stage one item from each.
    let cab_owner = Arc::new(TestOwner {
        label: "/private/folder/Pacific.wav".into(),
        rev: Mutex::new(1),
    });
    let studio_owner = Arc::new(TestOwner {
        label: "Take 2.wav".into(),
        rev: Mutex::new(1),
    });
    let cab_lease = shelf
        .register_owner(
            HostId::new("cabinet").unwrap(),
            ProviderId::new("fs").unwrap(),
            cab_owner.clone(),
        )
        .unwrap();
    let studio_lease = shelf
        .register_owner(
            HostId::new("studio").unwrap(),
            ProviderId::new("recordings").unwrap(),
            studio_owner,
        )
        .unwrap();

    let cab_item = cab_lease
        .stage(
            ObjectRef::wav("cabinet", "fs", "1").unwrap(),
            Description::wav("Pacific.wav"),
            Some(Duration::from_secs(60)),
        )
        .unwrap();
    let studio_item = studio_lease
        .stage(
            ObjectRef::wav("studio", "recordings", "1").unwrap(),
            Description::wav("Take 2.wav"),
            Some(Duration::from_secs(60)),
        )
        .unwrap();

    let exported: Arc<Mutex<Vec<ExportedPayload>>> = Arc::default();
    let sink_ref = exported.clone();
    let host = DesktopShelfHost::new(directory, shelf.clone(), ExportRegistry::standard());
    let mut provider = host.provider(
        SHELL,
        Arc::new(move |payload| sink_ref.lock().unwrap().push(payload)),
    );

    let events: Arc<Mutex<Vec<Event>>> = Arc::default();
    let ev_ref = events.clone();
    let handle = Handle::new(
        "desktop_shelf",
        Path::new("."),
        Data::Nil,
        Arc::new(move |event| ev_ref.lock().unwrap().push(event)),
    );
    provider.start(&handle).unwrap();
    drive_provider(&mut ws, &mut provider, &handle, &events);

    // Unauthorized sender rejected cleanly.
    provider.receive(
        &handle,
        "intruder",
        Data::map([
            ("action", "remove".into()),
            ("item", cab_item.id.as_str().into()),
        ]),
    );
    let reply_events: Vec<Event> = events.lock().unwrap().drain(..).collect();
    assert!(reply_events.iter().any(|e| {
        matches!(e, Event::Sent { to, msg, .. }
            if to == "intruder"
            && msg.get("shelf_reply").and_then(|r| r.get("code")).and_then(Data::as_str) == Some("denied"))
    }));
    assert!(shelf.get(&cab_item.id).is_ok());

    // 1. Play with two eligible players -> opens explicit chooser, runs neither player yet.
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "choose_play".into()),
            ("item", cab_item.id.as_str().into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    assert_eq!(spy_a.plays.load(Ordering::Relaxed), 0);
    assert_eq!(spy_b.plays.load(Ordering::Relaxed), 0);
    let pending = ws
        .slot(SHELL)
        .unwrap()
        .state_field("pending_choice")
        .unwrap();
    let Some(Data::List(candidates)) = pending.get("candidates") else {
        panic!("expected candidates list in pending_choice: {pending:?}");
    };
    assert_eq!(candidates.len(), 2);

    // 2. Explicitly choose Monitor Player -> fresh recipient-bound grant runs Monitor Player only.
    let monitor = candidates
        .iter()
        .find(|c| c.get("app").and_then(Data::as_str) == Some("player.monitor"))
        .unwrap();
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "pick_player".into()),
            ("item", cab_item.id.as_str().into()),
            ("command", "audio.play-object".into()),
            ("app", "player.monitor".into()),
            (
                "instance",
                monitor
                    .get("instance")
                    .and_then(Data::as_str)
                    .unwrap()
                    .into(),
            ),
            (
                "generation",
                monitor
                    .get("generation")
                    .and_then(Data::as_str)
                    .unwrap()
                    .into(),
            ),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    assert_eq!(spy_b.plays.load(Ordering::Relaxed), 1);
    assert_eq!(spy_a.plays.load(Ordering::Relaxed), 0);

    // 3. Save preference for Primary Player -> next Play routes directly to Primary Player.
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "set_preference".into()),
            ("app", "player.primary".into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "choose_play".into()),
            ("item", studio_item.id.as_str().into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    assert_eq!(spy_a.plays.load(Ordering::Relaxed), 1);
    assert_eq!(spy_b.plays.load(Ordering::Relaxed), 1);

    // 4. Foreign export delivers ONLY standard audio/wav payload with sanitized basename.
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "export_foreign".into()),
            ("item", cab_item.id.as_str().into()),
            ("media_type", "audio/wav".into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    let payloads = exported.lock().unwrap();
    assert_eq!(payloads.len(), 1);
    assert_eq!(payloads[0].media_type, "audio/wav");
    assert_eq!(payloads[0].suggested_name, "Pacific.wav");
    assert_eq!(payloads[0].bytes, SILENT_WAV);
    drop(payloads);

    // 5. Expire via clock, relink through UI, then revoke & remove.
    *clock.lock().unwrap() += Duration::from_secs(61);
    *cab_owner.rev.lock().unwrap() = 2;
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "relink".into()),
            ("item", cab_item.id.as_str().into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    assert_eq!(
        shelf.get(&cab_item.id).unwrap().object.revision.as_str(),
        "2"
    );

    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "revoke".into()),
            ("item", cab_item.id.as_str().into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "export_foreign".into()),
            ("item", cab_item.id.as_str().into()),
            ("media_type", "audio/wav".into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    // Revoked export was refused; foreign sink received nothing new.
    assert_eq!(exported.lock().unwrap().len(), 1);

    ws.send(
        SHELL,
        SHELL,
        Data::map([
            ("shelf_action", "remove".into()),
            ("item", cab_item.id.as_str().into()),
        ]),
    );
    drive_provider(&mut ws, &mut provider, &handle, &events);
    assert_eq!(shelf.list(None, 16).unwrap().total, 1);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    drop(studio_lease);
    drop(cab_lease);
}
