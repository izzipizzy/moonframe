//! Per-thread counters for the disposable GPUI inbox replay only.
use std::{
    cell::RefCell,
    ops::Range,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Pane {
    trim: bool,
    mounts: usize,
    mount: Duration,
    items: Duration,
    built: usize,
    shown: usize,
    constructed: usize,
}

thread_local! {
    static PANES: RefCell<[Pane; 2]> = RefCell::default();
}

fn side(owner: &str) -> usize {
    match owner {
        "left" => 0,
        "right" => 1,
        _ => panic!("unexpected inbox owner {owner}"),
    }
}

pub(crate) fn begin(case: &str) {
    let trim = std::env::var_os("GPUI_TRIM_SIBLING").is_some();
    PANES.replace(["left", "right"].map(|owner| Pane {
        trim: trim && (case == "refresh" || (matches!(case, "left" | "right") && case != owner)),
        ..Pane::default()
    }));
}

pub(crate) fn mount<T>(owner: &str, build: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = build();
    let elapsed = start.elapsed();
    PANES.with_borrow_mut(|panes| {
        let pane = &mut panes[side(owner)];
        pane.mounts += 1;
        pane.mount += elapsed;
    });
    result
}

// Retain the original absolute indices even when skipping buffered rows.
pub(crate) fn offsets(owner: &str, built: &Range<usize>, shown: &Range<usize>) -> Range<usize> {
    PANES.with_borrow_mut(|panes| {
        let pane = &mut panes[side(owner)];
        pane.built += built.len();
        pane.shown += shown.len();
        if pane.trim {
            assert!(built.start <= shown.start && built.end >= shown.end);
            shown.start - built.start..shown.end - built.start
        } else {
            0..built.len()
        }
    })
}

pub(crate) fn items(owner: &str, start: Instant, count: usize) {
    let elapsed = start.elapsed();
    PANES.with_borrow_mut(|panes| {
        let pane = &mut panes[side(owner)];
        pane.items += elapsed;
        pane.constructed += count;
    });
}

pub(crate) fn finish(paints: usize) {
    let panes = PANES.take();
    for (owner, p) in ["left", "right"].into_iter().zip(panes) {
        assert_eq!(p.mounts, paints);
        assert_eq!(
            p.constructed,
            if p.trim {
                p.shown
            } else {
                p.built
            }
        );
        assert!(p.mount >= p.items);
        eprintln!(
            "pane_work {owner},{},{},{},{},{},{},{}",
            p.trim,
            p.mounts,
            p.built,
            p.shown,
            p.constructed,
            p.mount.as_secs_f64() * 1000.,
            p.items.as_secs_f64() * 1000.
        );
    }
}
