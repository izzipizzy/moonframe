//! One ordered file worker per workspace, only while its authority holds.
use {
    crate::app::{Context, MoonframeApp, Roots, Task, paths},
    futures::StreamExt as _,
    moonframe_core::{DEVTOOLS, Data, Devtools},
    moonframe_providers::source_files::SourceFiles,
    std::path::{Path, PathBuf},
};

pub(super) struct Session {
    owner_source: PathBuf,
    roots: Roots,
    files: SourceFiles,
    pending: usize,
    _listener: Task<()>,
}

impl MoonframeApp {
    pub(in crate::app) fn cancel_source_files(&mut self) {
        if let Some(session) = self.devtools.source.take() {
            self.devtools.interrupted |= session.pending != 0;
        }
        self.clear_source_ticket();
    }

    /// Revoking Developer Mode stops delivery too. If the tools return,
    /// let them retry an interrupted save without losing the draft.
    fn clear_source_ticket(&mut self) {
        if self.devtools.interrupted && !crate::release() && self.mod_trusted(DEVTOOLS) {
            self.devtools.interrupted = false;
            self.workspace.send(
                DEVTOOLS,
                DEVTOOLS,
                Data::map([("cancel_source", true.into())]),
            );
        }
    }

    /// A normal reload can race the reply to the very save that triggered
    /// it. Keep that reply for the same trusted owner, never a replacement.
    pub(in crate::app) fn recheck_source_files(&mut self) {
        if let Some(session) = &self.devtools.source
            && (crate::release()
                || !self.mod_trusted(DEVTOOLS)
                || self.workspace.roots() != &session.roots
                || self.workspace.slot(DEVTOOLS).and_then(|slot| slot.source())
                    != Some(session.owner_source.as_path()))
        {
            self.cancel_source_files();
        } else {
            self.clear_source_ticket();
        }
    }

    pub(super) fn submit_source(&mut self, request: Devtools, cx: &mut Context<Self>) {
        self.recheck_source_files();
        if self.devtools.source.is_none() {
            self.devtools.source = self.start_source_files(cx);
        }
        let result = match &mut self.devtools.source {
            Some(session) => session
                .files
                .submit(request)
                .inspect(|()| session.pending += 1),
            None => Err(SourceFiles::unavailable(&request)),
        };
        if let Err(reply) = result {
            self.deliver(DEVTOOLS, reply, cx);
        }
    }

    fn start_source_files(&mut self, cx: &mut Context<Self>) -> Option<Session> {
        let owner_source = self.workspace.slot(DEVTOOLS)?.source()?.to_owned();
        let roots = self.workspace.roots().clone();
        let layers = roots.layers().map(Path::to_path_buf).collect();
        let (wake, mut wakes) = futures::channel::mpsc::unbounded();
        #[cfg(test)]
        let after_wake = self.devtools.after_wake.take();
        let files = SourceFiles::new(layers, paths::overlay, move || {
            let _ = wake.unbounded_send(());
            #[cfg(test)]
            if let Some(observe) = &after_wake {
                observe();
            }
        })
        .inspect_err(|error| tracing::warn!("cannot start DevTools file worker: {error}"))
        .ok()?;
        let listener = cx.spawn(async move |app, cx| {
            while wakes.next().await.is_some() {
                while wakes.try_recv().is_ok() {}
                if app.update(cx, Self::source_replies).is_err() {
                    break;
                }
            }
        });
        Some(Session {
            owner_source,
            roots,
            files,
            pending: 0,
            _listener: listener,
        })
    }

    fn source_replies(&mut self, cx: &mut Context<Self>) {
        self.recheck_source_files();
        let before = self.workspace.views_run();
        while let Some(session) = &mut self.devtools.source {
            let Some(reply) = session.files.try_recv() else {
                break;
            };
            session.pending -= 1;
            self.workspace.send(DEVTOOLS, DEVTOOLS, reply);
            if self.workspace.has_outgoing() {
                self.forward(DEVTOOLS, cx);
            }
        }
        if self.devtools_open() && self.workspace.views_run() != before {
            cx.notify();
        }
    }

    #[cfg(all(test, unix, feature = "markdown", feature = "studio"))]
    pub(crate) fn after_source_wake(&mut self, observe: impl Fn() + Send + 'static) {
        self.devtools.after_wake = Some(Box::new(observe));
    }
}
