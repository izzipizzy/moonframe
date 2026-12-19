//! Only the host's committed file drop can supply a path. The capture
//! callback must defer all file access to Selection::read.
use {
    super::{
        DesktopHost, DesktopSession, Error, Job, PLAY, Reply, RequestId, Selection, SendReply,
        Workspace, player_contract,
    },
    moonframe_core::SHELL,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

type DropCapture = fn(&Path) -> Result<Selection, Error>;

#[derive(Clone)]
pub(super) struct PlayerDrop {
    main: PathBuf,
    capture: DropCapture,
}

impl DesktopHost {
    /// Pin the installed shell source. Supply the same path used by the loader.
    pub fn with_player_drop(mut self, player_main: PathBuf, capture: DropCapture) -> Self {
        self.player_drop = Some(PlayerDrop {
            main: player_main,
            capture,
        });
        self
    }

    pub(super) fn is_player_source(&self, ws: &Workspace) -> bool {
        self.player_drop.as_ref().is_some_and(|player| {
            ws.slot(SHELL).and_then(|slot| slot.source()) == Some(player.main.as_path())
        })
    }

    pub(super) fn drop_capture(&self, ws: &Workspace) -> Option<DropCapture> {
        let player = self.player_drop.as_ref()?;
        (self.is_player_source(ws) && player_contract(ws)).then_some(player.capture)
    }
}

impl DesktopSession {
    /// Dispatch a native drop, never a hover or a request from Luau.
    #[allow(clippy::too_many_arguments)]
    pub fn drop_files(
        &mut self,
        ws: &Workspace,
        owner: &str,
        generation: u64,
        command: &str,
        paths: &[PathBuf],
        send: impl Fn(Reply) + Send + Sync + 'static,
    ) {
        if ws.desktop_generation(owner) != Some(generation) {
            return;
        }
        let send: SendReply = Arc::new(send);
        let job = Job::new(owner, generation, RequestId::random().to_string(), None);
        let reject = |error| job.emit(&send, 1, "failed", Some(error));
        if owner != SHELL || command != PLAY {
            return reject(Error::Denied);
        }
        let Some(capture) = self.host.drop_capture(ws) else {
            return reject(Error::Denied);
        };
        let [path] = paths else {
            return reject(Error::Unsupported);
        };
        if !path.is_absolute() {
            return reject(Error::Denied);
        }
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        {
            return reject(Error::Unsupported);
        }
        self.start(ws, &job, &send, || capture(path));
    }
}
