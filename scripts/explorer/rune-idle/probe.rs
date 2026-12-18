// Compiled only in the scratch archive's inbox test.
use {
    crate::Ui,
    rune::Runtime,
    std::{
        cell::Cell,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Instant,
    },
};

#[derive(Default)]
pub(crate) struct Owner {
    nodes: Cell<usize>,
    mounts: Cell<usize>,
    ms: Cell<f64>,
    rows: Cell<usize>,
    rows_ms: Cell<f64>,
}

impl Owner {
    pub(crate) fn node(&self) {
        self.nodes.set(self.nodes.get() + 1);
    }

    pub(crate) fn mount(&self, start: Instant) {
        self.ms.set(self.ms.get() + elapsed(start));
        self.mounts.set(self.mounts.get() + 1);
    }

    pub(crate) fn rows(&self, start: Instant, rows: usize) {
        self.rows_ms.set(self.rows_ms.get() + elapsed(start));
        self.rows.set(self.rows.get() + rows);
    }
}

fn elapsed(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

#[derive(Default)]
pub(crate) struct Probe {
    left: Owner,
    right: Owner,
    other: Owner,
    wakes: Arc<AtomicUsize>,
}

impl Probe {
    pub(crate) fn owner(&self, owner: &str) -> &Owner {
        match owner {
            "left" => &self.left,
            "right" => &self.right,
            _ => &self.other,
        }
    }

    pub(crate) fn connect(window: &mut Runtime<Ui>) {
        let wakes = window.state.probe.wakes.clone();
        window.set_live_waker(Arc::new(move || {
            wakes.fetch_add(1, Ordering::Relaxed);
        }));
    }
}

pub(crate) fn measure(window: &mut Runtime<Ui>, case: &str, step: usize, dt: f64) -> bool {
    let before = window.stats.commits;
    let views = window.state.workspace().views_run();
    let probe = &mut window.state.probe;
    probe.left = Owner::default();
    probe.right = Owner::default();
    rune::take_frame_phases();
    let start = Instant::now();
    let animating = window.frame(dt);
    let total = elapsed(start);
    let [view, _, layout, _, paint, ..] = rune::take_frame_phases();
    let commits = window.stats.commits - before;
    let views = window.state.workspace().views_run() - views;
    let (idle, sources) = rune::inbox_decision(window);
    let timer = window.wake_deadline().is_some();
    let live = window.live_pending();
    let probe = &window.state.probe;
    let wakes = probe.wakes.load(Ordering::Relaxed);
    let instances = window.instances.len();
    let [l, r] = [&probe.left, &probe.right];
    let winner = matches!(case, "left" | "right");
    let build = winner || case == "invalidate";
    assert_eq!(views, usize::from(winner));
    assert_eq!(commits, u64::from(build));
    for owner in [l, r] {
        assert_eq!(owner.mounts.get(), usize::from(build));
        assert_eq!(owner.nodes.get() > 0, build);
        assert_eq!(owner.rows.get() > 0, build);
        assert!(owner.rows_ms.get() <= owner.ms.get());
    }
    if !build {
        assert_eq!((view, layout), (0., 0.));
    }
    assert_eq!(animating, window.animating);
    let (animating, timer, live) = (u8::from(animating), u8::from(timer), u8::from(live));
    let rests = u8::from(idle);
    if step > 0 {
        eprintln!("motion {step},{animating},{sources},{rests},{timer},{live},{wakes},{instances}");
        if !idle {
            return false;
        }
    }
    eprintln!(
        "native {case},{total},{view},{},{},{},{},{views},{commits},{paint},{instances},{animating},{sources},{rests},{timer},{live},{wakes},{},{},{},{}",
        l.ms.get(),
        r.ms.get(),
        l.nodes.get(),
        r.nodes.get(),
        l.rows.get(),
        r.rows.get(),
        l.rows_ms.get(),
        r.rows_ms.get()
    );
    idle
}
