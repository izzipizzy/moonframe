use {
    crate::{
        source_files::{
            CommitError,
            commit::{CANDIDATE, MODULE, PREVIOUS, Pending, destination, exclusive, read},
            commit_reviewed,
        },
        window_agent::{
            WindowAgent,
            proposal::{ApprovedPatch, module::ModuleReview},
        },
    },
    moonframe_core::{ActionPermission, CaptureError, CaptureGrant, SemanticAction, Workspace},
    serde_json::json,
    std::{
        fs,
        io::Write,
        os::unix::fs::symlink,
        path::{Path, PathBuf},
        sync::{Arc, mpsc},
        thread,
        time::Duration,
    },
    tempfile::TempDir,
};

const SOURCE: &str = r#"local action = ui.declare_action {
    action = "doc.save", id = "draft", effects = {"write"},
    available = function() return false, "clean" end,
}
return mod { view = function()
    return ui.column {
        ui.text { "Save this draft", },
        action.button(nil, ui.button "Save"),
    }
end }"#;
const OWNER: &str = "document";
const OTHER: &str = "-- an independent edit";
const WAIT: Duration = Duration::from_secs(5);

struct Project {
    _dir: TempDir,
    root: PathBuf,
    target: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(
            root.join(MODULE),
            r#"return mod { view = function() return ui.mount "document" end }"#,
        )
        .unwrap();
        let folder = root.join("mods").join(OWNER);
        fs::create_dir_all(&folder).unwrap();
        let target = folder.join(MODULE);
        fs::write(&target, SOURCE).unwrap();
        Self {
            _dir: dir,
            root,
            target,
        }
    }

    fn approve(&self) -> ApprovedPatch {
        let mut ws = Workspace::open(self.root.as_path(), false);
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let grant = CaptureGrant {
            owner: OWNER,
            inputs: &[],
        };
        let (agent, client) = WindowAgent::new(grant);
        let (mut agent, reviews) = agent
            .with_actions(ActionPermission::Read)
            .with_inspection()
            .with_hint_proposals(SOURCE, "Save this draft", SemanticAction {
                action: "doc.save".into(),
                id: "draft".into(),
            });
        agent.install(&mut ws, Arc::new(|| {}));
        ws.finish_capture_pick(|_| Some(OWNER.into()));
        let revision = ws.component_revision(OWNER, grant).unwrap();
        let proposed = client
            .submit(json!({
                "method":"propose", "owner":OWNER, "revision":revision,
                "action":"doc.save", "id":"draft", "change":"hint_bold"
            }))
            .unwrap();
        agent.drain_live(&mut ws);
        assert_eq!(
            proposed.try_recv().unwrap(),
            json!({"proposed":true, "changed_styles":1})
        );
        let review = reviews.try_recv().unwrap();
        let approved = review.approve(SOURCE);
        agent.drain_live(&mut ws);
        let patch = approved.try_recv().unwrap().unwrap();
        let denied = client.submit(json!({"method":"commit"})).unwrap();
        agent.drain_live(&mut ws);
        assert!(denied.try_recv().unwrap().get("error").is_some());
        assert_eq!(fs::read_to_string(&self.target).unwrap(), SOURCE);
        patch
    }

    fn stage(&self) -> Pending {
        let dir = destination(&self.root, OWNER).unwrap();
        let before = read(&dir, MODULE).unwrap();
        Pending::stage(dir, MODULE.into(), before, "reviewed".into()).unwrap()
    }

    fn private(&self) -> PathBuf {
        self.target
            .parent()
            .unwrap()
            .read_dir()
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|entry| entry.extension().is_some_and(|ext| ext == "devtools"))
            .unwrap()
    }
}

fn commit(app: &Path, owner: &str, patch: ApprovedPatch) -> Result<(), CommitError> {
    let (send, wake) = mpsc::channel();
    let done = commit_reviewed(app.into(), owner, patch, move || {
        send.send(thread::current().id()).unwrap();
    })
    .unwrap();
    assert_ne!(wake.recv_timeout(WAIT).unwrap(), thread::current().id());
    done.try_recv().unwrap()
}

#[test]
fn worker_publishes_only_the_retained_patch_and_keeps_the_previous_inode() {
    let app = Project::new();
    let patch = app.approve();
    let expected = SOURCE.replace(
        "Save this draft\",",
        "Save this draft\", weight = \"bold\",",
    );
    let mut old = fs::OpenOptions::new()
        .append(true)
        .open(&app.target)
        .unwrap();
    commit(&app.root, OWNER, patch).unwrap();
    old.write_all(OTHER.as_bytes()).unwrap();
    assert_eq!(fs::read_to_string(&app.target).unwrap(), expected);
    assert_eq!(
        fs::read_to_string(app.private().join(PREVIOUS)).unwrap(),
        format!("{SOURCE}{OTHER}")
    );
}

#[test]
fn host_must_allow_the_same_owner_and_all_baseline_bytes_must_match() {
    let app = Project::new();
    assert_eq!(
        commit(&app.root, "elsewhere", app.approve()),
        Err(CommitError::Denied)
    );
    let approved = app.approve();
    let changed = SOURCE.replace("write", "other");
    fs::write(&app.target, &changed).unwrap();
    assert_eq!(
        commit(&app.root, OWNER, approved),
        Err(CommitError::Conflict)
    );
    assert_eq!(fs::read_to_string(&app.target).unwrap(), changed);
}

#[test]
fn refuses_aliases_and_escapes() {
    let app = Project::new();
    let outside = Project::new();
    for owner in [
        "",
        ".",
        "..",
        "../../other",
        "doc/other",
        ".git",
        "shell",
        "document#2",
    ] {
        assert_eq!(
            destination(&app.root, owner).unwrap_err(),
            CommitError::Denied
        );
    }
    let temp = std::env::temp_dir().canonicalize().unwrap();
    for root in [Path::new("/"), &temp, &app.root.join("mods/..")] {
        assert_eq!(destination(root, OWNER).unwrap_err(), CommitError::Denied);
    }

    let patch = app.approve();
    fs::remove_file(&app.target).unwrap();
    fs::hard_link(&outside.target, &app.target).unwrap();
    assert_eq!(commit(&app.root, OWNER, patch), Err(CommitError::Denied));
    fs::remove_file(&app.target).unwrap();
    symlink(&outside.target, &app.target).unwrap();
    let dir = destination(&app.root, OWNER).unwrap();
    assert_eq!(read(&dir, MODULE), Err(CommitError::Denied));
    fs::remove_file(&app.target).unwrap();
    let mods = app.root.join("mods");
    fs::remove_dir_all(&mods).unwrap();
    symlink(outside.root.join("mods"), &mods).unwrap();
    assert_eq!(
        destination(&app.root, OWNER).unwrap_err(),
        CommitError::Denied
    );
    let linked = app.root.join("app");
    symlink(&outside.root, &linked).unwrap();
    assert_eq!(
        destination(&linked, OWNER).unwrap_err(),
        CommitError::Denied
    );
    assert_eq!(fs::read_to_string(outside.target).unwrap(), SOURCE);
}

// Force competing rename operations at each boundary without timing sleeps.
fn replace(path: &Path, text: &str) {
    let next = path.with_extension("other");
    fs::write(&next, text).unwrap();
    fs::rename(next, path).unwrap();
}

#[test]
fn replacement_after_staging_is_restored_without_publication() {
    let app = Project::new();
    let pending = app.stage();
    replace(&app.target, OTHER);
    assert_eq!(
        pending.publish(&app.root, OWNER),
        Err(CommitError::Conflict)
    );
    assert_eq!(fs::read_to_string(&app.target).unwrap(), OTHER);
}

#[test]
fn second_writer_wins_during_publication_or_restoration() {
    for displaced in [SOURCE, OTHER] {
        let app = Project::new();
        let pending = app.stage();
        replace(&app.target, displaced);
        exclusive(&pending.folder, MODULE, &pending.private, PREVIOUS).unwrap();
        replace(&app.target, "newest");
        assert_eq!(pending.finish(), Err(CommitError::Recovery));
        assert_eq!(fs::read_to_string(&app.target).unwrap(), "newest");
        assert_eq!(
            fs::read_to_string(app.private().join(PREVIOUS)).unwrap(),
            displaced
        );
    }
}

#[test]
fn simultaneous_replacements_never_lose_a_competitor() {
    for round in 0..20 {
        let app = Project::new();
        let pending = app.stage();
        let race_publication = round % 2 == 0;
        if race_publication {
            exclusive(&pending.folder, MODULE, &pending.private, PREVIOUS).unwrap();
        }
        let gate = std::sync::Barrier::new(2);
        let next = app.target.with_extension("other");
        fs::write(&next, OTHER).unwrap();
        let outcome = thread::scope(|scope| {
            let writer = scope.spawn(|| {
                gate.wait();
                fs::rename(next, &app.target).unwrap();
            });
            gate.wait();
            let result = if race_publication {
                pending.finish()
            } else {
                pending.publish(&app.root, OWNER)
            };
            writer.join().unwrap();
            result
        });
        assert!(matches!(
            outcome,
            Ok(()) | Err(CommitError::Conflict | CommitError::Recovery)
        ));
        assert_eq!(fs::read_to_string(&app.target).unwrap(), OTHER);
    }
}

#[test]
fn changed_staging_file_and_disappearing_target_fail_closed() {
    let app = Project::new();
    let pending = app.stage();
    replace(&app.private().join(CANDIDATE), OTHER);
    assert_eq!(
        pending.publish(&app.root, OWNER),
        Err(CommitError::Conflict)
    );
    assert_eq!(fs::read_to_string(&app.target).unwrap(), SOURCE);
    let pending = app.stage();
    fs::remove_file(&app.target).unwrap();
    assert_eq!(
        pending.publish(&app.root, OWNER),
        Err(CommitError::Conflict)
    );
    assert!(!app.target.exists());
}

#[test]
fn moved_module_cannot_redirect_a_staged_write() {
    let app = Project::new();
    let pending = app.stage();
    let folder = app.target.parent().unwrap();
    let old = folder.with_file_name("moved");
    fs::rename(folder, &old).unwrap();
    fs::create_dir(folder).unwrap();
    fs::write(&app.target, SOURCE).unwrap();
    assert_eq!(
        pending.publish(&app.root, OWNER),
        Err(CommitError::Conflict)
    );
    assert_eq!(fs::read_to_string(old.join(MODULE)).unwrap(), SOURCE);
    assert_eq!(fs::read_to_string(&app.target).unwrap(), SOURCE);
}

#[test]
fn local_review_is_bound_to_the_loaded_instance_draw_and_exact_source() {
    let app = Project::new();
    fs::write(
        app.root.join(MODULE),
        r#"return mod { view = function() return ui.mount { "document", id = "left" } end }"#,
    )
    .unwrap();
    let mut ws = Workspace::open(app.root.as_path(), false);
    let owner = "document#left";
    let grant = CaptureGrant { owner, inputs: &[] };
    let revision = ws.component_revision(owner, grant).unwrap();
    let draw = ws.capture_component(owner, &revision, grant).unwrap();
    let review = || ModuleReview::new(&draw, OWNER, SOURCE, OTHER).unwrap();
    assert!(matches!(
        ModuleReview::new(&draw, owner, SOURCE, OTHER),
        Err(CaptureError::Denied)
    ));
    assert!(matches!(
        ModuleReview::new(&draw, OWNER, SOURCE, SOURCE),
        Err(CaptureError::Unsupported)
    ));
    assert!(matches!(
        ModuleReview::new(&draw, "different", SOURCE, OTHER)
            .unwrap()
            .approve(&ws, grant, SOURCE),
        Err(CaptureError::Denied)
    ));
    assert!(matches!(
        review().approve(
            &ws,
            CaptureGrant {
                owner: OWNER,
                inputs: &[]
            },
            SOURCE
        ),
        Err(CaptureError::Denied)
    ));
    let unrelated = format!("{SOURCE}\n-- another copy");
    assert!(matches!(
        ModuleReview::new(&draw, OWNER, &unrelated, OTHER)
            .unwrap()
            .approve(&ws, grant, &unrelated),
        Err(CaptureError::Stale)
    ));
    assert!(matches!(
        review().approve(&ws, grant, &unrelated),
        Err(CaptureError::Stale)
    ));
    let accepted = review().approve(&ws, grant, SOURCE).unwrap();
    assert_eq!(accepted.owner(), OWNER);
    assert_eq!(accepted.apply_to(SOURCE).unwrap(), OTHER);
    ws.reload();
    assert!(review().approve(&ws, grant, SOURCE).is_err());
    assert_eq!(fs::read_to_string(&app.target).unwrap(), SOURCE);
}

#[test]
fn module_review_cannot_follow_a_copy_or_undo_over_new_source() {
    let app = Project::new();
    let copy = Project::new();
    let grant = CaptureGrant {
        owner: OWNER,
        inputs: &[],
    };
    let mut ws = Workspace::open(app.root.as_path(), false);
    let changed = SOURCE.replace("Save this draft", "Save the file");
    let approve = |ws: &Workspace, before, after| {
        let revision = ws.component_revision(OWNER, grant).unwrap();
        let draw = ws.capture_component(OWNER, &revision, grant).unwrap();
        ModuleReview::new(&draw, OWNER, before, after)
            .unwrap()
            .approve(ws, grant, before)
            .unwrap()
    };
    assert_eq!(
        commit(&copy.root, OWNER, approve(&ws, SOURCE, &changed)),
        Err(CommitError::Denied)
    );
    assert_eq!(fs::read_to_string(&copy.target).unwrap(), SOURCE);
    commit(&app.root, OWNER, approve(&ws, SOURCE, &changed)).unwrap();
    ws.reload();
    let undo = approve(&ws, &changed, SOURCE);
    replace(&app.target, OTHER);
    assert_eq!(commit(&app.root, OWNER, undo), Err(CommitError::Conflict));
    assert_eq!(fs::read_to_string(&app.target).unwrap(), OTHER);
}

#[test]
fn shared_source_requires_every_current_consumer_and_checks_again_at_publish() {
    use {crate::window_agent::proposal::module::ComponentReview, moonframe_core::Data};
    const LEAF: &str = r#"return component { build = function(p) return ui.text { if p then p.value else "empty" } end }"#;
    const UPDATED: &str = r#"return component { build = function() return ui.text "hidden" end }"#;
    const TARGET: &str = "component:leaf";
    let app = Project::new();
    let folder = app.root.join("components");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("leaf.luau");
    fs::write(&path, LEAF).unwrap();
    fs::write(
        folder.join("outer.luau"),
        r#"local inner = use "leaf"
        return component { build = function(p) return inner(p) end }"#,
    )
    .unwrap();
    fs::write(
        app.root.join(MODULE),
        r#"return mod { view = function()
        return ui.row { ui.mount "left", ui.mount "right", ui.mount "third" }
    end }"#,
    )
    .unwrap();
    for (owner, name) in [("left", "leaf"), ("right", "outer"), ("third", "leaf")] {
        let dir = app.root.join("mods").join(owner);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join(MODULE),
            format!(
                r#"return mod {{ view = function(_,app)
            if not app.{owner} then return ui.text "empty" end
            return use "{name}" {{ value = app.{owner} }}
        end }}"#
            ),
        )
        .unwrap();
    }
    let mut ws = Workspace::open(app.root.as_path(), false);
    ws.set_host("left", Data::from("left draft"));
    ws.set_host("right", Data::from("right draft"));
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let capture = |ws: &Workspace, grant: CaptureGrant<'_>| {
        let revision = ws.component_revision(grant.owner, grant).unwrap();
        ws.capture_component(grant.owner, &revision, grant).unwrap()
    };
    let left = CaptureGrant {
        owner: "left",
        inputs: &["left"],
    };
    let right = CaptureGrant {
        owner: "right",
        inputs: &["right"],
    };
    let a = capture(&ws, left);
    let b = capture(&ws, right);
    let review = || ComponentReview::new("leaf", LEAF, UPDATED).unwrap();
    let both = [(&a, left), (&b, right)];
    for invalid in [&[][..], &both[..1], &[(&a, left), (&a, left)], &[
        (&a, right),
        (&b, left),
    ]] {
        assert!(matches!(
            review().approve(&ws, invalid, LEAF),
            Err(CaptureError::Denied)
        ));
    }
    assert!(matches!(
        review().approve(&ws, &both, OTHER),
        Err(CaptureError::Stale)
    ));
    assert!(matches!(
        ComponentReview::new("leaf", OTHER, UPDATED)
            .unwrap()
            .approve(&ws, &both, OTHER),
        Err(CaptureError::Stale)
    ));
    let accepted = review().approve(&ws, &both, LEAF).unwrap();
    assert_eq!(accepted.owner(), TARGET);
    assert_eq!(
        commit(&app.root, "leaf", accepted),
        Err(CommitError::Denied)
    );
    ws.set_host("right", Data::from("new draft"));
    assert!(matches!(
        review().approve(&ws, &both, LEAF),
        Err(CaptureError::Stale)
    ));
    let current = capture(&ws, right);
    let fresh = [(&a, left), (&current, right)];
    let patch = review().approve(&ws, &fresh, LEAF).unwrap();
    ws.set_host("third", Data::from("third draft"));
    assert!(matches!(
        review().approve(&ws, &fresh, LEAF),
        Err(CaptureError::Denied)
    ));
    replace(&path, OTHER);
    assert_eq!(commit(&app.root, TARGET, patch), Err(CommitError::Conflict));
    assert_eq!(fs::read_to_string(path).unwrap(), OTHER);
}
