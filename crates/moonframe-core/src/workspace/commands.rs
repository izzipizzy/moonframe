//! Bind deferred work to a loaded owner, independent of its view revision.

use {
    super::*,
    crate::DesktopCommand,
    std::{
        cell::Cell,
        hash::BuildHasher,
        sync::{
            Arc, Weak,
            atomic::{AtomicBool, Ordering},
        },
    },
};

/// Only a replacement or unmount loses its controls. Dropping a whole
/// workspace detaches the source window and leaves admitted playback alone.
#[derive(Default)]
pub(super) struct PreviewOwner {
    /// The load whose first view succeeded. A rejected replacement advances
    /// the diagnostic load count but keeps the previous owner and stop flag.
    pub(super) load: u64,
    stop: Cell<Weak<AtomicBool>>,
}

impl Slot {
    pub(super) fn stop_desktop_preview(&self) {
        if let Some(stop) = self.desktop_preview.stop.take().upgrade() {
            stop.store(true, Ordering::Release);
        }
    }
}

pub(super) fn disabled() -> SharedData {
    static FLAGS: std::sync::LazyLock<SharedData> =
        std::sync::LazyLock::new(|| SharedData::new(flags(false, &[])));
    FLAGS.clone()
}

fn flags(available: bool, features: &[&str]) -> Data {
    Data::map([
        ("available", Data::Bool(available)),
        (
            "features",
            Data::map(features.iter().copied().map(|key| (key, Data::Bool(true)))),
        ),
    ])
}

impl Workspace {
    /// Public presentation flags only. The host still checks every request.
    pub fn set_desktop(&mut self, available: bool, features: &[&str]) -> usize {
        self.set_host("desktop", flags(available, features))
    }

    /// The active root declaration. A rejected reload retains the last good
    /// module, including its declarations.
    pub fn desktop_commands(&self) -> &[DesktopCommand] {
        self.shell
            .module
            .as_ref()
            .map_or(&[], Module::desktop_commands)
    }

    /// Captured before the requesting update can redraw or unmount its owner.
    /// Recheck this value before dispatch as well as when posting each reply.
    pub fn desktop_generation(&self, owner: &str) -> Option<u64> {
        if self.inert || owner.starts_with(DEMO) {
            return None;
        }
        let slot = self.slot(owner)?;
        slot.module.as_ref()?;
        if slot.desktop_preview.load == 0 || slot.rollback.is_some() {
            return None;
        }
        Some(
            slot.action_key
                .hash_one((owner, slot.desktop_preview.load, "desktop"))
                .max(1),
        )
    }

    /// After reserving the player, bind its stop flag to this exact owner.
    /// Reloading cannot hand a previous operation to a new module. The weak
    /// reference never keeps a job alive and is private to the host.
    pub fn bind_desktop_preview(
        &self,
        owner: &str,
        generation: u64,
        stop: &Arc<AtomicBool>,
    ) -> bool {
        if self.desktop_generation(owner) != Some(generation) {
            return false;
        }
        let Some(slot) = self.slot(owner) else {
            return false;
        };
        slot.stop_desktop_preview();
        slot.desktop_preview.stop.set(Arc::downgrade(stop));
        true
    }

    /// Deliver only to the original mounted slot. Use a reserved sender so
    /// relative instance names under the receiver cannot shadow that slot.
    pub fn reply_desktop(&mut self, owner: &str, generation: u64, msg: Data) -> bool {
        if self.desktop_generation(owner) != Some(generation) {
            return false;
        }
        self.send("app:desktop", owner, msg);
        true
    }
}
