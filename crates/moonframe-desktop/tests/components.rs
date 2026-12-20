#![allow(clippy::unwrap_used)]

use {
    moonframe_desktop::{
        ComponentId, ComponentRegistry, ComponentSpec, Error, MountBinding, OperationId,
        PLAYER_TRANSPORT_VERSION, SizeConstraints, StateSchema, TransportCommand,
        TransportCommandKind, TransportController, TransportSnapshot, TransportState,
    },
    std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    },
};

struct FakePlayer {
    state: Mutex<TransportSnapshot>,
    commands: AtomicUsize,
    starts: AtomicUsize,
}

impl FakePlayer {
    fn new(op: OperationId, total_frames: u64, sample_rate: u32) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(TransportSnapshot::initial(
                op,
                PLAYER_TRANSPORT_VERSION,
                TransportState::Playing,
                0,
                total_frames,
                sample_rate,
            )),
            commands: AtomicUsize::new(0),
            starts: AtomicUsize::new(1),
        })
    }

    fn advance(&self, frame: u64) -> TransportSnapshot {
        let mut state = self.state.lock().unwrap();
        state.position_frames = frame.min(state.total_frames);
        state.clone()
    }
}

impl TransportController for FakePlayer {
    fn snapshot(&self) -> TransportSnapshot {
        self.state.lock().unwrap().clone()
    }

    fn control(&self, command: TransportCommand) -> Result<TransportSnapshot, Error> {
        self.commands.fetch_add(1, Ordering::SeqCst);
        let mut state = self.state.lock().unwrap();
        if state.state.is_terminal() {
            return Err(Error::Stale);
        }
        match command {
            TransportCommand::Pause => {
                state.state = TransportState::Paused;
            },
            TransportCommand::Resume => {
                if state.state != TransportState::Playing {
                    state.state = TransportState::Playing;
                    self.starts.fetch_add(1, Ordering::SeqCst);
                }
            },
            TransportCommand::Seek { frame } => {
                state.position_frames = frame.min(state.total_frames);
            },
            TransportCommand::Stop => {
                state.state = TransportState::Cancelled;
            },
        }
        Ok(state.clone())
    }
}

fn fresh_op() -> OperationId {
    serde_json::from_str(&format!("\"{}\"", uuid::Uuid::new_v4())).unwrap()
}

#[test]
fn two_views_share_one_stream_for_pause_seek_and_resume() {
    let registry = ComponentRegistry::new();
    let op = fresh_op();
    let player = FakePlayer::new(op, 144_000, 48_000);
    let export = registry
        .export(
            "player",
            ComponentSpec::player_transport(),
            op,
            player.clone(),
        )
        .unwrap();

    let all = [
        TransportCommandKind::Pause,
        TransportCommandKind::Resume,
        TransportCommandKind::Seek,
        TransportCommandKind::Stop,
    ];
    let cabinet = registry
        .mount(
            &export,
            MountBinding::controlled("cabinet.browser", all).unwrap(),
        )
        .unwrap();
    let detached = registry
        .mount(
            &export,
            MountBinding::controlled("player.transport", all).unwrap(),
        )
        .unwrap();

    let mut sub_cabinet = cabinet.subscribe(0).unwrap();
    let mut sub_detached = detached.subscribe(0).unwrap();

    // Both views receive the initial playing snapshot.
    let s1 = sub_cabinet.recv().unwrap();
    let s2 = sub_detached.recv().unwrap();
    assert_eq!(s1, s2);
    assert_eq!(s1.state, TransportState::Playing);
    assert_eq!(s1.position_frames, 0);

    // Pause from detached view.
    export.publish(player.advance(24_000));
    let paused = detached.send(TransportCommand::Pause).unwrap();
    assert_eq!(paused.state, TransportState::Paused);
    assert_eq!(paused.position_frames, 24_000);

    // Both views coalesce to the paused state at the exact same position.
    assert_eq!(sub_cabinet.recv().unwrap(), paused);
    assert_eq!(sub_detached.recv().unwrap(), paused);

    // Seek from Cabinet while paused stays paused and updates both views.
    let sought = cabinet
        .send(TransportCommand::Seek { frame: 72_000 })
        .unwrap();
    assert_eq!(sought.state, TransportState::Paused);
    assert_eq!(sought.position_frames, 72_000);
    assert_eq!(sought.progress_permille(), 500);
    assert_eq!(player.starts.load(Ordering::SeqCst), 1);

    assert_eq!(sub_cabinet.recv().unwrap(), sought);
    assert_eq!(sub_detached.recv().unwrap(), sought);

    // Resume from detached view resumes from 72_000.
    let resumed = detached.send(TransportCommand::Resume).unwrap();
    assert_eq!(resumed.state, TransportState::Playing);
    assert_eq!(resumed.position_frames, 72_000);
    assert_eq!(sub_cabinet.recv().unwrap(), resumed);
    assert_eq!(sub_detached.recv().unwrap(), resumed);
}

#[test]
fn read_only_mount_cannot_control_and_hidden_view_gets_zero_wakeups() {
    let registry = ComponentRegistry::new();
    let op = fresh_op();
    let player = FakePlayer::new(op, 96_000, 48_000);
    let export = registry
        .export(
            "player",
            ComponentSpec::player_transport(),
            op,
            player.clone(),
        )
        .unwrap();

    let readonly = registry
        .mount(&export, MountBinding::read_only("cabinet.inline").unwrap())
        .unwrap();
    let mut sub = readonly.subscribe(0).unwrap();
    assert_eq!(sub.recv().unwrap().position_frames, 0);

    // Read-only view cannot pause, seek or stop.
    assert_eq!(readonly.send(TransportCommand::Pause), Err(Error::Denied));
    assert_eq!(
        readonly.send(TransportCommand::Seek { frame: 100 }),
        Err(Error::Denied)
    );
    assert_eq!(readonly.send(TransportCommand::Stop), Err(Error::Denied));
    assert_eq!(player.commands.load(Ordering::SeqCst), 0);

    // Hide the view: multiple updates produce zero deliveries or wakeups.
    readonly.set_visible(false);
    export.publish(player.advance(10_000));
    export.publish(player.advance(20_000));
    export.publish(player.advance(30_000));
    assert_eq!(sub.try_recv().unwrap(), None);
    assert_eq!(sub.recv_timeout(Duration::from_millis(25)).unwrap(), None);

    // Show the view again: receives ONE coalesced latest snapshot.
    readonly.set_visible(true);
    let latest = sub
        .recv_timeout(Duration::from_millis(50))
        .unwrap()
        .unwrap();
    assert_eq!(latest.position_frames, 30_000);
    assert_eq!(sub.try_recv().unwrap(), None);
}

#[test]
fn close_revoke_disconnect_and_reconnect_require_renewed_authority_without_replay() {
    let registry = ComponentRegistry::new();
    let op = fresh_op();
    let player = FakePlayer::new(op, 48_000, 48_000);
    let export = registry
        .export(
            "player",
            ComponentSpec::player_transport(),
            op,
            player.clone(),
        )
        .unwrap();

    let all = [
        TransportCommandKind::Pause,
        TransportCommandKind::Resume,
        TransportCommandKind::Seek,
        TransportCommandKind::Stop,
    ];
    let primary = registry
        .mount(
            &export,
            MountBinding::controlled("cabinet.browser", all).unwrap(),
        )
        .unwrap();
    let detached = registry
        .mount(
            &export,
            MountBinding::controlled("player.transport", all).unwrap(),
        )
        .unwrap();
    let extra = registry
        .mount(
            &export,
            MountBinding::controlled("player.extra", all).unwrap(),
        )
        .unwrap();

    let mut sub_primary = primary.subscribe(0).unwrap();
    let mut sub_detached = detached.subscribe(0).unwrap();
    let mut sub_extra = extra.subscribe(0).unwrap();
    sub_primary.recv().unwrap();
    sub_detached.recv().unwrap();
    sub_extra.recv().unwrap();

    // Closing detached drops its subscription without interrupting playback.
    detached.unmount();
    assert_eq!(sub_detached.try_recv(), Err(Error::Unavailable));
    assert_eq!(registry.active_mount_count(&export), 2);
    assert_eq!(primary.snapshot().unwrap().state, TransportState::Playing);

    // Revoking one mount affects only that mount.
    assert!(registry.revoke_mount(extra.id()));
    assert_eq!(sub_extra.try_recv(), Err(Error::Unavailable));
    assert_eq!(extra.send(TransportCommand::Pause), Err(Error::Unavailable));
    assert_eq!(
        primary.send(TransportCommand::Pause).unwrap().state,
        TransportState::Paused
    );
    assert_eq!(sub_primary.recv().unwrap().state, TransportState::Paused);

    // Disconnect (owner lost) notifies visible mounts with Unknown, no replay.
    export.disconnect();
    let lost = sub_primary.recv().unwrap();
    assert_eq!(lost.state, TransportState::Unknown);
    assert_eq!(sub_primary.try_recv(), Err(Error::Unavailable));
    assert_eq!(
        primary.send(TransportCommand::Resume),
        Err(Error::Unavailable)
    );
    assert_eq!(player.starts.load(Ordering::SeqCst), 1);

    // Player restarts with a new export (paused): old mount stays dead, new mount succeeds without auto-play.
    let op2 = fresh_op();
    let restarted = FakePlayer::new(op2, 48_000, 48_000);
    restarted.control(TransportCommand::Pause).unwrap();
    let export2 = registry
        .export(
            "player",
            ComponentSpec::player_transport(),
            op2,
            restarted.clone(),
        )
        .unwrap();
    assert_eq!(
        primary.send(TransportCommand::Resume),
        Err(Error::Unavailable)
    );

    let reconnected = registry
        .mount(
            &export2,
            MountBinding::controlled("cabinet.browser", all).unwrap(),
        )
        .unwrap();
    assert_eq!(
        reconnected.snapshot().unwrap().state,
        TransportState::Paused
    );
    assert_eq!(restarted.starts.load(Ordering::SeqCst), 1);
}

#[test]
fn unknown_version_renders_safe_unavailable_view_and_rejects_spec_errors() {
    let registry = ComponentRegistry::new();
    let op = fresh_op();
    let player = FakePlayer::new(op, 48_000, 48_000);

    // Reject invalid descriptors.
    let mut bad_size = ComponentSpec::player_transport();
    bad_size.size = SizeConstraints {
        min_width: 400,
        min_height: 120,
        default_width: 300,
        default_height: 120,
        max_width: None,
        max_height: None,
    };
    assert_eq!(
        registry
            .export("player", bad_size, op, player.clone())
            .err(),
        Some(Error::Invalid)
    );

    let mut bad_schema = ComponentSpec::player_transport();
    bad_schema.state_schema = StateSchema {
        name: "player.transport".into(),
        version: 1,
        fields: vec!["state".into(), "state".into()],
    };
    assert_eq!(
        registry
            .export("player", bad_schema, op, player.clone())
            .err(),
        Some(Error::Invalid)
    );

    // Export future version 2 and mount with a v1-only viewer.
    let mut v2 = ComponentSpec::player_transport();
    v2.id = ComponentId::new("player.transport").unwrap();
    v2.version = 2;
    let export = registry.export("player", v2, op, player.clone()).unwrap();

    // Duplicate active export for same owner/component/op is rejected.
    let mut v2_dup = ComponentSpec::player_transport();
    v2_dup.version = 2;
    assert_eq!(
        registry.export("player", v2_dup, op, player.clone()).err(),
        Some(Error::Conflict)
    );

    let mount = registry
        .mount(
            &export,
            MountBinding::controlled("cabinet.browser", [TransportCommandKind::Pause])
                .unwrap()
                .with_versions(1..=1),
        )
        .unwrap();
    assert!(!mount.is_compatible());
    assert!(mount.allowed_commands().is_empty());
    let snap = mount.snapshot().unwrap();
    assert_eq!(snap.state, TransportState::Unavailable);
    assert_eq!(snap.code, Some(Error::Unsupported));
    assert_eq!(mount.send(TransportCommand::Pause), Err(Error::Unsupported));

    let mut sub = mount.subscribe(0).unwrap();
    let delivered = sub.recv().unwrap();
    assert_eq!(delivered.state, TransportState::Unavailable);
    assert_eq!(delivered.code, Some(Error::Unsupported));
}

#[test]
fn a_late_control_reply_cannot_replace_newer_progress_or_another_operation() {
    struct Delayed {
        initial: TransportSnapshot,
        during_command: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        calls: AtomicUsize,
    }
    impl TransportController for Delayed {
        fn snapshot(&self) -> TransportSnapshot {
            self.initial.clone()
        }

        fn control(&self, _: TransportCommand) -> Result<TransportSnapshot, Error> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let mut late = self.snapshot();
            if let Some(callback) = self.during_command.lock().unwrap().take() {
                callback();
            } else {
                late.op = fresh_op();
            }
            late.state = TransportState::Paused;
            Ok(late)
        }
    }

    let registry = ComponentRegistry::new();
    let op = fresh_op();
    let controller = Arc::new(Delayed {
        initial: FakePlayer::new(op, 144_000, 48_000).snapshot(),
        during_command: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    let export = Arc::new(
        registry
            .export(
                "player",
                ComponentSpec::player_transport(),
                op,
                controller.clone(),
            )
            .unwrap(),
    );
    let mounted = registry
        .mount(
            &export,
            MountBinding::controlled("cabinet", [TransportCommandKind::Pause]).unwrap(),
        )
        .unwrap();
    let mut foreign = export.snapshot();
    foreign.op = fresh_op();
    foreign.state = TransportState::Paused;
    assert!(export.publish(foreign).is_none());
    let publisher = export.clone();
    *controller.during_command.lock().unwrap() = Some(Box::new(move || {
        let mut tick = publisher.snapshot();
        tick.position_frames = 24_000;
        publisher.publish(tick).unwrap();
    }));
    let latest = mounted.send(TransportCommand::Pause).unwrap();
    assert_eq!(latest.position_frames, 24_000);
    assert_eq!(latest.state, TransportState::Playing);
    assert_eq!(mounted.send(TransportCommand::Pause), Err(Error::Invalid));
    assert_eq!(export.snapshot(), latest);
    let mut done = latest;
    done.state = TransportState::Completed;
    export.publish(done).unwrap();
    assert_eq!(
        mounted.send(TransportCommand::Pause),
        Err(Error::Unavailable)
    );
    assert_eq!(controller.calls.load(Ordering::Relaxed), 2);
}
