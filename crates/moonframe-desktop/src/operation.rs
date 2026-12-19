//! One retained snapshot per operation. Watchers never enqueue progress.
use {
    crate::{Error, identifiers, lock},
    serde::{Deserialize, Serialize},
    std::{
        fmt,
        sync::{
            Arc, Condvar, Mutex, PoisonError,
            atomic::{AtomicBool, Ordering},
        },
    },
    uuid::Uuid,
};

identifiers!(RequestId);
pub type Sequence = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct OperationId(Uuid);

impl TryFrom<String> for OperationId {
    type Error = Error;

    fn try_from(value: String) -> Result<Self, Error> {
        let id = Uuid::parse_str(&value).map_err(|_| Error::Invalid)?;
        if id.to_string() != value {
            return Err(Error::Invalid);
        }
        Ok(Self(id))
    }
}

impl From<OperationId> for String {
    fn from(value: OperationId) -> Self {
        value.to_string()
    }
}

impl fmt::Display for OperationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Accepted,
    Running,
    Completed,
    Failed,
    Cancelled,
    Unknown,
}

impl State {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub op: OperationId,
    #[serde(with = "crate::decimal")]
    pub seq: Sequence,
    pub state: State,
    pub code: Option<Error>,
    /// Permille, when known.
    pub progress: Option<u16>,
}

pub(crate) struct Operation {
    id: OperationId,
    latest: Mutex<Snapshot>,
    changed: Condvar,
    cancel: AtomicBool,
    detached: AtomicBool,
}

impl Operation {
    pub(crate) fn new() -> Arc<Self> {
        let id = OperationId(Uuid::new_v4());
        Arc::new(Self {
            id,
            latest: Mutex::new(Snapshot {
                op: id,
                seq: 1,
                state: State::Accepted,
                code: None,
                progress: None,
            }),
            changed: Condvar::new(),
            cancel: AtomicBool::new(false),
            detached: AtomicBool::new(false),
        })
    }

    pub(crate) fn detach(&self) {
        let _snapshot = lock(&self.latest);
        self.detached.store(true, Ordering::Release);
        self.changed.notify_all();
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        lock(&self.latest).clone()
    }

    pub(crate) fn cancel(&self) -> Snapshot {
        let snapshot = lock(&self.latest);
        if !snapshot.state.is_terminal() {
            self.cancel.store(true, Ordering::Release);
        }
        snapshot.clone()
    }

    pub(crate) fn lost(&self) -> bool {
        self.transition(State::Unknown, None)
    }

    fn transition(&self, next: State, code: Option<Error>) -> bool {
        let mut current = lock(&self.latest);
        if current.state.is_terminal()
            || current.state == next
            || (next == State::Running && current.state != State::Accepted)
            || (next == State::Completed && current.state == State::Accepted)
        {
            return false;
        }
        current.seq += 1;
        current.state = next;
        current.code = code;
        self.changed.notify_all();
        true
    }
}

/// Only the owner can publish outcomes. Losing the last reporter before
/// confirmation leaves an observable unknown outcome instead of a silent retry.
#[derive(Clone)]
pub struct Reporter(Arc<Owner>);

struct Owner(Arc<Operation>);

impl Drop for Owner {
    fn drop(&mut self) {
        self.0.lost();
    }
}

impl Reporter {
    pub(crate) fn new(operation: Arc<Operation>) -> Self {
        Self(Arc::new(Owner(operation)))
    }

    fn operation(&self) -> &Operation {
        &self.0.0
    }

    pub fn id(&self) -> OperationId {
        self.operation().id
    }

    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.operation().cancel
    }

    pub fn cancel_requested(&self) -> bool {
        self.cancel_flag().load(Ordering::Acquire)
    }

    pub(crate) fn stopped(&self) -> bool {
        self.cancel_requested()
            || !matches!(
                lock(&self.operation().latest).state,
                State::Accepted | State::Running
            )
    }

    pub fn progress(&self, permille: u16) -> bool {
        let mut current = lock(&self.operation().latest);
        if current.state != State::Running || permille > 1000 || current.progress == Some(permille)
        {
            return false;
        }
        current.progress = Some(permille);
        current.seq += 1;
        self.operation().changed.notify_all();
        true
    }

    pub fn running(&self) -> bool {
        self.operation().transition(State::Running, None)
    }

    pub fn complete(&self) -> bool {
        self.operation().transition(State::Completed, None)
    }

    pub fn cancelled(&self) -> bool {
        self.operation().transition(State::Cancelled, None)
    }

    pub fn fail(&self, code: Error) -> bool {
        self.operation().transition(State::Failed, Some(code))
    }

    pub fn unknown(&self) -> bool {
        self.operation().lost()
    }
}

/// Blocking reads belong on workers. A slow consumer can observe sequence gaps.
pub struct Subscription {
    operation: Arc<Operation>,
    after: Sequence,
}

impl Subscription {
    pub(crate) fn new(operation: Arc<Operation>, after: Sequence) -> Self {
        Self { operation, after }
    }

    pub fn try_recv(&mut self) -> Result<Option<Snapshot>, Error> {
        self.next_snapshot(false)
    }

    pub fn recv(&mut self) -> Result<Snapshot, Error> {
        self.next_snapshot(true)?.ok_or(Error::Unavailable)
    }

    fn next_snapshot(&mut self, wait: bool) -> Result<Option<Snapshot>, Error> {
        let mut latest = lock(&self.operation.latest);
        loop {
            if self.operation.detached.load(Ordering::Acquire) {
                return Err(Error::Unavailable);
            }
            if latest.seq > self.after {
                self.after = latest.seq;
                return Ok(Some(latest.clone()));
            }
            if !wait {
                return Ok(None);
            }
            if latest.state.is_terminal() || latest.state == State::Unknown {
                return Err(Error::Unavailable);
            }
            latest = self
                .operation
                .changed
                .wait(latest)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}
