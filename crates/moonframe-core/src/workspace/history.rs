//! An opt-in per-instance timeline. No state, message bodies or row values.
//! Reading or enabling it never schedules work or invalidates the view.
use {
    crate::{
        Slot, ViewCause, Workspace,
        module::Reads,
        perf::{ProviderInput, ProviderRevision},
        workspace::{Versions, render::BUILT},
    },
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
    pub source_revision: Option<ProviderRevision>,
    pub work: ViewWork,
    pub elapsed: Duration,
    /// Whether the call completed without an update or view error.
    pub succeeded: bool,
}

#[derive(Default)]
pub(super) struct History {
    samples: VecDeque<ViewSample>,
    inputs: Vec<(String, ProviderInput)>,
}

impl History {
    /// Freeze only direct, versioned dependencies of this full evaluation.
    /// An all-keys read cannot establish which provider produced the content.
    pub(super) fn built(&mut self, reads: &Reads, versions: &Versions) {
        self.inputs.clear();
        if let Reads::Keys(keys) = reads {
            self.inputs.extend(keys.iter().filter_map(|key| {
                let revision = versions.sources.get(key)?;
                (!BUILT.contains(&key.as_str())).then(|| (key.clone(), *revision))
            }));
        }
    }

    pub(super) fn record(
        &mut self,
        start: Instant,
        work: ViewWork,
        succeeded: bool,
        source_revision: Option<ProviderRevision>,
    ) {
        let elapsed = start.elapsed();
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(ViewSample {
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
        self.history
            .iter()
            .flat_map(|history| history.samples.iter())
    }

    /// The revision of a direct provider input at the last successful full
    /// view build while tracing. Cache hits and list refills retain that build.
    /// This identifies a dependency, not a particular row or a painted frame.
    pub fn drawn_input(&self, key: &str) -> Option<ProviderInput> {
        self.drawn.as_ref()?;
        self.history
            .as_ref()?
            .inputs
            .iter()
            .find_map(|(name, revision)| (name == key).then_some(*revision))
    }
}
