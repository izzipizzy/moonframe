//! Shared native fixture for the two first submissions in files-attempts.md.
//! Only this headless test driver waits for the disposable write.
use {
    moonframe_core::{CaptureGrant, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed, window_agent::proposal::module::ModuleReview,
    },
    std::{fs, path::Path, time::Duration},
};

const START: &str = include_str!("../../../../scripts/explorer/authoring/starter.luau");
const OWNER: &str = "explorer#files";

pub(crate) struct Trial {
    pub(crate) single_mod: bool,
    starter: String,
    candidate: String,
}

impl Trial {
    pub(crate) fn ordinary() -> Self {
        let candidate = START
            .replace(
                "local ROW_HEIGHT = 24",
                "local ROW_HEIGHT = 24\nlocal SIZE_MIN_WIDTH = 240",
            )
            .replace("max_width = 240,", "max_width = SIZE_MIN_WIDTH,")
            .replace(">= 0 and entry.size", ">= SIZE_MIN_WIDTH and entry.size");
        Self {
            single_mod: false,
            starter: START.into(),
            candidate,
        }
    }

    pub(crate) fn declarative() -> Self {
        let starter = START
            .replace("\n\nlocal function line(", "\nlocal sizeColumn = table.freeze({ minWidth = 0, format = sizeLabel })\nlocal function line(")
            .replace(">= 0 and entry.size then sizeLabel(", ">= sizeColumn.minWidth and entry.size then sizeColumn.format(");
        let candidate = starter.replace("minWidth = 0,", "minWidth = 240,");
        Self {
            starter,
            candidate,
            single_mod: false,
        }
    }

    pub(crate) fn incremental(mut self) -> Self {
        self.single_mod = true;
        self
    }

    pub(crate) fn starter(&self) -> &str {
        &self.starter
    }

    pub(crate) fn candidate(&self) -> &str {
        &self.candidate
    }

    pub(crate) fn apply(&self, root: &Path, ws: &Workspace) {
        publish(root, ws, self.starter(), self.candidate());
    }

    pub(crate) fn undo(&self, root: &Path, ws: &Workspace) {
        publish(root, ws, self.candidate(), self.starter());
    }
}

fn publish(root: &Path, ws: &Workspace, before: &str, after: &str) {
    let grant = CaptureGrant {
        owner: OWNER,
        inputs: &["files"],
    };
    let revision = ws.component_revision(OWNER, grant).unwrap();
    let draw = ws.capture_component(OWNER, &revision, grant).unwrap();
    assert!(draw.replay().unwrap().matches);
    let review = ModuleReview::new(&draw, "explorer", before, after).unwrap();
    let file = root.join("mods/explorer/main.luau");
    let fresh = fs::read_to_string(&file).unwrap();
    let approved = review.approve(ws, grant, &fresh).unwrap();
    let receipt =
        commit_reviewed(root.canonicalize().unwrap(), "explorer", approved, || {}).unwrap();
    assert_eq!(
        receipt.recv_timeout(Duration::from_secs(5)).unwrap(),
        Ok(())
    );
    assert_eq!(fs::read_to_string(file).unwrap(), after);
}

/// Prove that both Files owners redrew, and that the shell only redrew
/// on the control path. A watcher wake alone proves neither.
pub(crate) struct Draws([String; 3]);

impl Draws {
    pub(crate) fn read(ws: &Workspace) -> Self {
        Self([moonframe_core::SHELL, "explorer", OWNER].map(|owner| {
            ws.component_revision(owner, CaptureGrant {
                owner,
                inputs: &["files"],
            })
            .unwrap()
        }))
    }

    pub(crate) fn check(&self, ws: &Workspace, single_mod: bool) {
        let after = Self::read(ws);
        assert_eq!(self.0[0] == after.0[0], single_mod, "shell draw");
        assert_ne!(self.0[1], after.0[1], "base mod");
        assert_ne!(self.0[2], after.0[2], "mounted mod");
    }
}
