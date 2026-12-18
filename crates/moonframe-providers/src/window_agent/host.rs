//! Reuse the main window's wake queue for a trusted, local-only host.
//! This variant never installs a picker or exposes an AgentClient.
use {
    crate::window_agent::WindowAgent,
    moonframe_core::{CaptureGrant, Workspace},
    std::sync::Arc,
};

type Wake = Arc<dyn Fn() + Send + Sync>;

pub(super) struct Local {
    bind: Option<Box<dyn FnOnce(Wake)>>,
    handle: Box<dyn FnMut(&Workspace)>,
}

impl Local {
    pub(super) fn install(&mut self, wake: Wake) {
        if let Some(bind) = self.bind.take() {
            bind(wake);
        }
    }

    pub(super) fn drain(&mut self, ws: &Workspace) {
        (self.handle)(ws);
    }
}

impl WindowAgent {
    /// Run a trusted Rust controller on this window's existing wake queue.
    /// No transport or Luau requests can reach the callback. Both callbacks
    /// run on the window thread and must return without waiting or doing I/O.
    pub fn local_host(
        bind: impl FnOnce(Wake) + 'static,
        handle: impl FnMut(&Workspace) + 'static,
    ) -> Self {
        let (mut agent, _) = Self::new(CaptureGrant {
            owner: "",
            inputs: &[],
        });
        agent.local = Some(Box::new(Local {
            bind: Some(Box::new(bind)),
            handle: Box::new(handle),
        }));
        agent
    }
}
