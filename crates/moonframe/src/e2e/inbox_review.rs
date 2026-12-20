//! One disposable component, two independently captured owners. Shared by
//! both native drivers so they review and publish the same authored bytes.
use {
    moonframe_core::{
        ActionPermission, ActionScope, CaptureError, CaptureGrant, Data, Node, SemanticAction,
        Workspace, perf::ProviderRevision,
    },
    moonframe_providers::{
        source_files::commit_reviewed, window_agent::proposal::module::ComponentReview,
    },
    std::{fs, path::Path, time::Duration},
    tempfile::TempDir,
};

const SOURCE: &str = include_str!("../../../../scripts/explorer/authoring/inbox-starter.luau");
const OWNER: &str = include_str!("../../../moonframe-docs/examples/live_edit/owner.luau");
pub(crate) const FILE: &str = "components/conversation-list.luau";
pub(crate) const PICKS: [(&str, &str); 2] = [("left", "a"), ("right", "b")];
const GRANTS: [CaptureGrant<'_>; 2] = [
    CaptureGrant {
        owner: "left",
        inputs: &["left"],
    },
    CaptureGrant {
        owner: "right",
        inputs: &["right"],
    },
];

// GPUI forwards the outbox automatically. The shell can mark the end of
// each native provider's FIFO after undo without selecting another row.
const SHELL: &str = r#"
return mod {
    update = function(state, msg)
        return state, {
            {to = "provider:left", msg = msg}, {to = "provider:right", msg = msg},
        }
    end,
    view = function()
        return ui.row { height=256, gap="none",
            ui.column { class="left", width=360, ui.mount "left" },
            ui.column { class="right", width=360, ui.mount "right" },
        }
    end,
}
"#;

pub(crate) struct Trial {
    pub(crate) arm: &'static str,
    pub(crate) starter: String,
    pub(crate) candidate: String,
}

impl Trial {
    pub(crate) fn ordinary() -> Self {
        Self {
            arm: "ordinary",
            starter: SOURCE.into(),
            candidate: SOURCE.replace(r#""Draft: " .. preview"#, r#""Unsent draft""#),
        }
    }

    pub(crate) fn declarative() -> Self {
        let starter = SOURCE
            .replace("local function row(", "local draftPreview = table.freeze({ label = \"Draft: \", showText = true })\n\nlocal function row(")
            .replace(r#""Draft: " .. preview"#, "if draftPreview.showText then draftPreview.label .. preview else draftPreview.label");
        let candidate = starter.replace(
            r#"label = "Draft: ", showText = true"#,
            r#"label = "Unsent draft", showText = false"#,
        );
        Self {
            arm: "declarative",
            starter,
            candidate,
        }
    }

    fn sources(&self, change: Change) -> (&str, &str, (&str, &str)) {
        match change {
            Change::Apply => (&self.starter, &self.candidate, PICKS[0]),
            Change::Undo => (&self.candidate, &self.starter, PICKS[1]),
        }
    }

    /// Race approval with a real feed update in the *other* pane. The
    /// caller will start over from the still-selected row before writing.
    pub(crate) fn reject_stale(&self, root: &Path, ws: &mut Workspace, change: Change) {
        let (before, after, (picked, _)) = self.sources(change);
        let draws = GRANTS.map(|grant| {
            let revision = ws.component_revision(grant.owner, grant).unwrap();
            let capture = ws.capture_component(grant.owner, &revision, grant).unwrap();
            (capture, grant)
        });
        let evidence = draws.each_ref().map(|(draw, grant)| (draw, *grant));
        let preview = ComponentReview::new("conversation-list", before, after)
            .unwrap()
            .preview(ws, &evidence)
            .unwrap();
        match change {
            Change::Apply => refresh_right(ws),
            Change::Undo => newer(ws),
        }
        for (draw, grant) in evidence {
            let current = ws.component_revision(grant.owner, grant).unwrap();
            assert_eq!(current == draw.revision(), grant.owner == picked);
        }
        let fresh = fs::read_to_string(root.join(FILE)).unwrap();
        assert_eq!(fresh, before);
        assert!(matches!(
            preview.approve(ws, &fresh),
            Err(CaptureError::Stale)
        ));
        eprintln!(
            "inbox_stale,{},{change:?},picked={picked},peer_changed=true",
            self.arm
        );
    }

    pub(crate) fn publish(&self, root: &Path, ws: &Workspace, change: Change) {
        // Start from one selected row. Undo starts from the other pane
        // and must discover the peer with the newer draft.
        let (before, after, (owner, id)) = self.sources(change);
        let picked = ws
            .query_action(
                owner,
                ActionScope {
                    permission: ActionPermission::Read,
                    namespace: None,
                },
                &SemanticAction {
                    action: "inbox.open".into(),
                    id: id.into(),
                },
            )
            .unwrap();
        assert!(picked.item.selected);
        let consumers = ws
            .component_consumers(
                "conversation-list",
                &picked.owner,
                &picked.revision,
                &GRANTS,
            )
            .unwrap();
        let sandbox = project(after);
        let mut preview = Workspace::open_for_window(
            sandbox.path(),
            false,
            None,
            [("messaging".to_owned(), true)].into(),
        );
        populate(&mut preview);
        refresh_right(&mut preview);
        if matches!(change, Change::Undo) {
            newer(&mut preview);
        }
        for (owner, id) in PICKS {
            preview.send(owner, owner, Data::map([("select", Data::from(id))]));
        }
        assert_eq!(preview.take_outbox(), effects());
        change.result().check(&preview);
        let mut draws = Vec::new();
        for (grant, revision) in consumers {
            let draw = ws.capture_component(grant.owner, &revision, grant).unwrap();
            assert!(draw.replay().unwrap().matches);
            let candidate = preview.component_revision(grant.owner, grant).unwrap();
            let other = preview
                .capture_component(grant.owner, &candidate, grant)
                .unwrap();
            assert!(draw.matches_candidate(&other).unwrap());
            draws.push((draw, grant));
        }
        let file = root.join(FILE);
        let fresh = fs::read_to_string(&file).unwrap();
        let review = ComponentReview::new("conversation-list", before, after).unwrap();
        let evidence = draws
            .iter()
            .map(|(draw, grant)| (draw, *grant))
            .collect::<Vec<_>>();
        let approved = review.approve(ws, &evidence, &fresh).unwrap();
        let receipt = commit_reviewed(
            root.canonicalize().unwrap(),
            "component:conversation-list",
            approved,
            || {},
        )
        .unwrap();
        assert_eq!(
            receipt.recv_timeout(Duration::from_secs(5)).unwrap(),
            Ok(())
        );
        assert_eq!(fs::read_to_string(file).unwrap(), after);
    }
}

pub(crate) fn project(source: &str) -> TempDir {
    let stage = tempfile::tempdir().unwrap();
    let root = stage.path();
    fs::write(root.join("main.luau"), SHELL).unwrap();
    for (owner, _) in PICKS {
        let dir = root.join("mods").join(owner);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.luau"), OWNER.replace("TOPIC", owner)).unwrap();
        let provider = root.join("providers").join(owner);
        fs::create_dir_all(&provider).unwrap();
        fs::write(
            provider.join("provider.toml"),
            "kind = 'native'\ninterval = 50\n",
        )
        .unwrap();
    }
    fs::create_dir(root.join("components")).unwrap();
    fs::write(root.join(FILE), source).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    for name in [
        "style.luau",
        "components/avatar.luau",
        "components/count-bubble.luau",
    ] {
        fs::copy(app.join(name), root.join(name)).unwrap();
    }
    // Keep FSEvents from delivering setup writes to the new watcher.
    let dir = tempfile::tempdir().unwrap();
    fs::rename(root, dir.path()).unwrap();
    dir
}

pub(crate) fn effects() -> [(String, String, Data); 2] {
    PICKS.map(|(owner, id)| {
        (
            owner.into(),
            owner.into(),
            Data::map([("open", Data::from(id))]),
        )
    })
}

fn feed(preview: &str, mine: &str, left: bool) -> Data {
    Data::List(vec![
        Data::map([
            ("id", Data::from("a")),
            ("name", Data::from("Ari")),
            ("preview", Data::from(preview)),
            ("draft", Data::Bool(left)),
        ]),
        Data::map([
            ("id", Data::from("b")),
            ("name", Data::from("Bea")),
            ("preview", Data::from(mine)),
            ("mine", Data::Bool(true)),
            ("draft", Data::Bool(!left)),
        ]),
        Data::map([
            ("id", Data::from("c")),
            ("name", Data::from("Cal")),
            ("draft", Data::Bool(true)),
        ]),
    ])
}

fn stamp(request: u64) -> ProviderRevision {
    ProviderRevision {
        request,
        generation: request,
    }
}

pub(crate) fn populate(ws: &mut Workspace) {
    ws.set_host_revision(
        "left",
        feed("Private left", "On my way", true),
        Some(stamp(1)),
    );
    ws.set_host_revision(
        "right",
        feed("Bring lunch", "Earlier right", false),
        Some(stamp(6)),
    );
}

fn refresh_right(ws: &mut Workspace) {
    assert_eq!(
        ws.set_host_revision(
            "right",
            feed("Bring lunch", "Private right", false),
            Some(stamp(7))
        ),
        1
    );
}

fn newer(ws: &mut Workspace) {
    assert_eq!(
        ws.set_host_revision(
            "left",
            feed("Newer left", "On my way", true),
            Some(stamp(2))
        ),
        1
    );
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Change {
    Apply,
    Undo,
}

impl Change {
    pub(crate) fn result(self) -> Phase {
        match self {
            Self::Apply => Phase::Applied,
            Self::Undo => Phase::Undone,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Phase {
    Initial,
    Applied,
    Newer,
    Undone,
}

impl Phase {
    pub(crate) fn labels(self) -> [[&'static str; 2]; 2] {
        let draft = match self {
            Self::Initial => "Draft: Private left",
            Self::Applied | Self::Newer => "Unsent draft",
            Self::Undone => "Draft: Newer left",
        };
        let right = match self {
            Self::Initial | Self::Undone => "Draft: Private right",
            Self::Applied | Self::Newer => "Unsent draft",
        };
        [[draft, "You: On my way"], ["Bring lunch", right]]
    }

    pub(crate) fn check(self, ws: &Workspace) {
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        assert!(!ws.has_outgoing());
        let revision = if matches!(self, Self::Newer | Self::Undone) {
            2
        } else {
            1
        };
        assert_eq!(ws.host_revision("left"), Some(stamp(revision)));
        assert_eq!(ws.host_revision("right"), Some(stamp(7)));
        for ((owner, selected), labels) in PICKS.into_iter().zip(self.labels()) {
            let grant = CaptureGrant {
                owner,
                inputs: std::slice::from_ref(&owner),
            };
            ws.component_revision(owner, grant).unwrap();
            assert_eq!(
                ws.component_revision(owner, CaptureGrant { owner, inputs: &[] }),
                Err(CaptureError::Denied)
            );
            let state = ws.slot(owner).unwrap().state().unwrap().unwrap();
            assert_eq!(state.get("selected"), Some(&Data::from(selected)));
            let list = ws.list(owner, "threads").unwrap();
            let labels = [labels[0], labels[1], ""];
            assert_eq!(list.count, labels.len());
            assert_eq!(list.rows.len(), labels.len());
            for ((row, id), label) in list.rows.iter().zip(["a", "b", "c"]).zip(labels) {
                let action = row.semantic_action().unwrap();
                assert_eq!(action.action, "inbox.open");
                assert_eq!(action.id, id);
                assert!(matches!(row, Node::Stack(stack) if stack.selected == (id == selected)));
                assert_eq!(snippet(row), Some(label));
            }
        }
    }
}

fn snippet(node: &Node) -> Option<&str> {
    match node {
        Node::Text(text)
            if text.look.class.iter().any(|class| {
                matches!(
                    class.as_str(),
                    "conversation-list-draft" | "conversation-list-preview"
                )
            }) =>
        {
            Some(&text.text)
        },
        Node::Stack(stack) => stack.children.iter().find_map(snippet),
        _ => None,
    }
}
