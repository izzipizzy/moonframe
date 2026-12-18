//! Rebuild independent owners in at most two batches. Only owned snapshots
//! cross threads. The host predicate still runs in the original owner order.
use {
    crate::{CaptureError, Node, component::Library, workspace::capture::edit::library::job::Draw},
    std::{
        sync::atomic::{AtomicBool, Ordering},
        thread,
    },
};

type Pairs = Result<Vec<(Node, Node)>, CaptureError>;

// One extra sandbox across all concurrent requests. This bit owns no
// application data, and contention never waits or changes authorization.
static BUSY: AtomicBool = AtomicBool::new(false);

struct Permit<'a>(&'a AtomicBool);

impl<'a> Permit<'a> {
    fn acquire(busy: &'a AtomicBool) -> Option<Self> {
        busy.compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
            .ok()
            .map(|_| Self(busy))
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

fn batch(draws: Vec<Draw>, library: &Library) -> Pairs {
    draws.into_iter().map(|draw| draw.run(library)).collect()
}

pub(super) fn run(draws: Vec<Draw>, library: &Library) -> Pairs {
    // Amortize thread startup and cold bytecode over at least two owners.
    if draws.len() < 4 || !thread::available_parallelism().is_ok_and(|n| n.get() > 1) {
        return batch(draws, library);
    }
    let Some(_permit) = Permit::acquire(&BUSY) else {
        return batch(draws, library);
    };
    split(draws, library)
}

fn split(mut draws: Vec<Draw>, library: &Library) -> Pairs {
    let mut tail = draws.split_off(draws.len().div_ceil(2));
    let snapshot = library.snapshot();
    let (first, second) = thread::scope(|scope| {
        let helper = thread::Builder::new().spawn_scoped(scope, || {
            let local = Library::from_snapshot(snapshot);
            batch(std::mem::take(&mut tail), &local)
        });
        let first = batch(draws, library);
        // Join even on a rejected first batch. A panic yields no partial
        // evidence, and the first failing owner still determines the error.
        let second = helper
            .ok()
            .map(|task| task.join().unwrap_or(Err(CaptureError::Replay)));
        (first, second)
    });
    let mut pairs = first?;
    // A failed thread launch leaves all tail draws here untouched.
    pairs.extend(second.unwrap_or_else(|| batch(tail, library))?);
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use {
        crate::workspace::capture::edit::library::job::parallel::Permit,
        std::{sync::atomic::AtomicBool, thread},
    };

    #[test]
    fn overlapping_requests_cannot_each_start_a_helper() {
        let busy = AtomicBool::new(false);
        let first = Permit::acquire(&busy);
        assert!(first.is_some());
        thread::scope(|scope| {
            scope.spawn(|| assert!(Permit::acquire(&busy).is_none()));
        });
        drop(first);
        assert!(Permit::acquire(&busy).is_some());
    }
}
