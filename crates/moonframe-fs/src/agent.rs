//! Read-only access for agents to the live Cabinet, over MCP.
//!
//! Off unless the user opts in (the `agent_mcp` setting, or a writer's
//! `{"agent_mcp": true}`). While on, the provider hands its folders to
//! [`Share::publish`]; a background thread keeps the latest snapshot in a
//! private per-app folder. [`session`] mints one token per agent session;
//! `moonframe mcp cabinet` serves the snapshot to it ([`serve_stdio`]).
//! Turning it off, or dropping the [`Share`], deletes the snapshot and every
//! token; an ended session's server deletes its own.

mod grant;
mod query;
mod server;
mod snapshot;
#[cfg(test)]
mod tests;

#[cfg(test)]
use server::serve;
pub use server::serve_stdio;
pub(crate) use snapshot::{DirInput, Input};
use {
    snapshot::Snapshot,
    std::{
        path::PathBuf,
        sync::{Arc, Condvar, Mutex},
    },
};

/// What an agent session is told to start its server with.
pub struct Session {
    pub dir: PathBuf,
    pub token: String,
}

/// A session's grant, or `None` while the user has not opted in.
pub fn session() -> Option<Session> {
    let dir = grant::current()?;
    let token = grant::mint(&dir)?;
    Some(Session { dir, token })
}

#[derive(Default)]
struct Slot {
    pending: Option<Input>,
    stop: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    /// Held while the snapshot is written, so a stop waits for it.
    writing: Mutex<()>,
    wake: Condvar,
}

/// The provider's end: holds the writer thread while enabled.
#[derive(Default)]
pub(crate) struct Share {
    on: Option<(Arc<Shared>, PathBuf)>,
}

impl Share {
    pub fn enabled(&self) -> bool {
        self.on.is_some()
    }

    pub fn set_enabled(&mut self, enable: bool) {
        self.set_enabled_in(enable, grant::own_dir());
    }

    fn set_enabled_in(&mut self, enable: bool, dir: PathBuf) {
        if enable == self.on.is_some() {
            return;
        }
        if !enable {
            self.stop();
            return;
        }
        if grant::private_dir(&dir).is_err() {
            return;
        }
        grant::sweep(&grant::root(), &dir);
        let shared = Arc::new(Shared::default());
        let (worker, to) = (shared.clone(), dir.clone());
        if std::thread::Builder::new()
            .name("cabinet-mcp".into())
            .spawn(move || write_loop(&worker, &to))
            .is_err()
        {
            return;
        }
        grant::set_current(Some(dir.clone()));
        self.on = Some((shared, dir));
    }

    /// Hands over the Cabinet as it is; the latest wins. No-op when off.
    pub fn publish(&self, input: Input) {
        if let Some((shared, _)) = &self.on
            && let Ok(mut slot) = shared.slot.lock()
        {
            slot.pending = Some(input);
            shared.wake.notify_one();
        }
    }

    fn stop(&mut self) {
        if let Some((shared, dir)) = self.on.take() {
            grant::set_current(None);
            if let Ok(mut slot) = shared.slot.lock() {
                slot.stop = true;
                slot.pending = None;
                shared.wake.notify_one();
            }
            // After any write in flight; none follows a stop.
            let _writing = shared.writing.lock();
            grant::revoke_all(&dir);
        }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop();
    }
}

fn write_loop(shared: &Shared, dir: &std::path::Path) {
    loop {
        let job = {
            let Ok(mut slot) = shared.slot.lock() else {
                return;
            };
            loop {
                if slot.stop {
                    return;
                }
                if let Some(job) = slot.pending.take() {
                    break job;
                }
                slot = match shared.wake.wait(slot) {
                    Ok(s) => s,
                    Err(_) => return,
                };
            }
        };
        let bytes = Snapshot::build(&job).encode();
        drop(job);
        let Ok(_writing) = shared.writing.lock() else {
            return;
        };
        if shared.slot.lock().is_ok_and(|s| !s.stop) {
            let _ = grant::write_private(&grant::snapshot_path(dir), &bytes);
        }
    }
}
