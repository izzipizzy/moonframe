//! An opt-in per-instance timeline. No state, message bodies or row values.
//! Reading or enabling it never schedules work or invalidates the view.
use {
    crate::{Slot, ViewCause, Workspace},
    std::{
        collections::VecDeque,
        time::{Duration, Instant},
    },
};

const CAPACITY: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewWork {
    Update,
    Draw(ViewCause),
}

#[derive(Clone, Debug)]
pub struct ViewSample {
    /// Last native input revision for a specific app-key cache miss.
    /// None for updates, other causes and unversioned topics.
    pub source_revision: Option<crate::perf::ProviderRevision>,
    pub work: ViewWork,
    pub elapsed: Duration,
    /// Whether the call completed without an update or view error.
    pub succeeded: bool,
}

#[derive(Default)]
pub(super) struct History(VecDeque<ViewSample>);

impl History {
    pub(super) fn record(
        &mut self,
        start: Instant,
        work: ViewWork,
        succeeded: bool,
        source_revision: Option<crate::perf::ProviderRevision>,
    ) {
        let elapsed = start.elapsed();
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(ViewSample {
            source_revision,
            work,
            elapsed,
            succeeded,
        });
    }
}

impl Workspace {
    /// Start a fresh trace for one mounted instance, or release its buffer.
    /// Returns false for an unknown instance. Unmounting drops the trace.
    pub fn trace_view(&mut self, owner: &str, enabled: bool) -> bool {
        let Some(slot) = self.slot_mut(owner) else {
            return false;
        };
        slot.history = enabled.then(Box::default);
        true
    }
}

impl Slot {
    /// Up to 128 recent update and draw attempts, oldest first.
    pub fn view_history(&self) -> impl Iterator<Item = &ViewSample> {
        self.history.iter().flat_map(|history| history.0.iter())
    }
}
