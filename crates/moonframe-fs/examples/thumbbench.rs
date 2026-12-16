//! Thumbnail engine benchmark: real `moonframe_fs::thumbs::Engine`, serial
//! (1 worker) against parallel (N workers), plus a live and a recorded view.
//!
//! What is timed: viewport demand (`Engine::replace`) until the output is
//! reported by `Engine::ready()` and exists on disk. That includes decode,
//! resize and cache write, observed through the notify callback. It is NOT
//! presentation: no pixel here reached a display. Presentation needs the
//! foreground replay of the app.
//!
//! ```text
//! thumbbench compare --fixture DIR [--workers N] [--rounds 2] [--out DIR]
//! thumbbench live    --fixture DIR [--workers N]   (visual only, runs contend)
//! thumbbench replay  --trace FILE [--speed 1.0]    (recorded timings)
//! ```
//! Fixtures come from `scripts/thumbbench/fixture.py`.

// Any I/O failure or poisoned measurement invalidates the entire trial.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::HashMap,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use {moonframe_fs::thumbs::Engine, serde_json::json};

const COLS: usize = 8;

struct Cfg {
    fixture: PathBuf,
    workers: usize,
    size: u32,
    viewport: usize,
    screens: usize,
    step_ms: u64,
    settle_ms: u64,
    rounds: usize,
    out: PathBuf,
    trace: Option<PathBuf>,
    speed: f64,
}

/// One viewport epoch: the frozen visible denominator and when it began.
struct Epoch {
    label: &'static str,
    start_ms: f64,
    visible: Vec<usize>,
}

struct Run {
    mode: &'static str,
    workers: usize,
    wall_ms: f64,
    epochs: Vec<Epoch>,
    /// Item index -> first observed ready time (ms since run start) and bytes.
    ready: HashMap<usize, (f64, u64)>,
}

/// Live state shared with a renderer.
#[derive(Default)]
struct Live {
    label: String,
    visible: Vec<usize>,
    done: Vec<bool>,
    ready_total: usize,
    finished: bool,
    elapsed_ms: f64,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| usage());
    let mut cfg = Cfg {
        fixture: PathBuf::new(),
        workers: std::thread::available_parallelism().map_or(4, |n| n.get()),
        size: 256,
        viewport: 48,
        screens: 10,
        step_ms: 120,
        settle_ms: 8000,
        rounds: 2,
        out: PathBuf::from("target/thumbbench"),
        trace: None,
        speed: 1.0,
    };
    while let Some(a) = args.next() {
        let mut v = || args.next().unwrap_or_else(|| usage());
        match a.as_str() {
            "--fixture" => cfg.fixture = v().into(),
            "--workers" => cfg.workers = v().parse().unwrap_or_else(|_| usage()),
            "--size" => cfg.size = v().parse().unwrap_or_else(|_| usage()),
            "--viewport" => cfg.viewport = v().parse().unwrap_or_else(|_| usage()),
            "--screens" => cfg.screens = v().parse().unwrap_or_else(|_| usage()),
            "--step-ms" => cfg.step_ms = v().parse().unwrap_or_else(|_| usage()),
            "--settle-ms" => cfg.settle_ms = v().parse().unwrap_or_else(|_| usage()),
            "--rounds" => cfg.rounds = v().parse().unwrap_or_else(|_| usage()),
            "--out" => cfg.out = v().into(),
            "--trace" => cfg.trace = Some(v().into()),
            "--speed" => cfg.speed = v().parse().unwrap_or_else(|_| usage()),
            _ => usage(),
        }
    }
    match cmd.as_str() {
        "compare" => compare(&cfg),
        "live" => live(&cfg),
        "replay" => replay(&cfg),
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: thumbbench compare|live --fixture DIR [--workers N] [--size 256] [--viewport 48]\n\
         \x20      [--screens 10] [--step-ms 120] [--settle-ms 8000] [--rounds 2] [--out DIR]\n\
         \x20      thumbbench replay --trace FILE [--speed 1.0]"
    );
    std::process::exit(2)
}

fn list_fixture(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| {
            eprintln!("cannot read fixture {}: {e}", dir.display());
            std::process::exit(2)
        })
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jpg" || x == "jpeg"))
        .collect();
    v.sort();
    v
}

/// Scripted scroll: open, ten screens forward, reverse back, hold.
fn script(cfg: &Cfg, total: usize) -> Vec<(&'static str, usize)> {
    let v = cfg.viewport;
    let max_start = total.saturating_sub(v);
    let mut steps = vec![("open", 0)];
    for i in 1..=cfg.screens {
        steps.push(("scroll", (i * v).min(max_start)));
    }
    for i in (0..cfg.screens).rev() {
        steps.push(("reverse", (i * v).min(max_start)));
    }
    steps
}

/// The live set for one viewport: visible first, then overscan in the scroll
/// direction (two screens), the engine's priority order.
fn live_set(cfg: &Cfg, total: usize, start: usize, forward: bool) -> (Vec<usize>, Vec<usize>) {
    let v = cfg.viewport;
    let visible: Vec<usize> = (start..(start + v).min(total)).collect();
    let over: Vec<usize> = if forward {
        ((start + v).min(total)..(start + 3 * v).min(total)).collect()
    } else {
        (start.saturating_sub(2 * v)..start).rev().collect()
    };
    (visible, over)
}

fn run_once(
    cfg: &Cfg,
    files: &[PathBuf],
    mode: &'static str,
    workers: usize,
    live: Option<&Mutex<Live>>,
) -> Run {
    let temp = tempfile::tempdir().expect("isolated cache dir");
    let cache = temp.path().to_owned();
    let wake = Arc::new((Mutex::new(false), Condvar::new()));
    let w2 = wake.clone();
    let engine = Engine::new(workers, cache, move || {
        *w2.0.lock().unwrap() = true;
        w2.1.notify_one();
    });
    let index: HashMap<&Path, usize> = files
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_path(), i))
        .collect();
    let steps = script(cfg, files.len());
    let t0 = Instant::now();
    let ms = |t: Instant| t.duration_since(t0).as_secs_f64() * 1000.0;
    let mut epochs: Vec<Epoch> = Vec::new();
    let ready: std::cell::RefCell<HashMap<usize, (f64, u64)>> = Default::default();
    let mut prev = 0usize;
    let mut poll = |epochs: &[Epoch]| {
        let now = Instant::now();
        for (path, size, out) in engine.ready() {
            if size != cfg.size {
                continue;
            }
            let Some(&i) = index.get(path.as_path()) else {
                continue;
            };
            if ready.borrow().contains_key(&i) {
                continue;
            }
            // Only count outputs that really exist; empty files are failures.
            let bytes = std::fs::metadata(&out).map_or(0, |m| m.len());
            if bytes == 0 {
                continue;
            }
            ready.borrow_mut().insert(i, (ms(now), bytes));
        }
        if let (Some(l), Some(e)) = (live, epochs.last()) {
            let mut l = l.lock().unwrap();
            l.label = e.label.to_string();
            l.visible.clone_from(&e.visible);
            l.done = e
                .visible
                .iter()
                .map(|i| ready.borrow().contains_key(i))
                .collect();
            l.ready_total = ready.borrow().len();
            l.elapsed_ms = ms(now);
        }
    };
    let wait =
        |until: Instant, poll: &mut dyn FnMut(&[Epoch]), epochs: &[Epoch], stop_when_done: bool| {
            loop {
                poll(epochs);
                if Instant::now() >= until {
                    return;
                }
                if stop_when_done {
                    // handled by caller through `until`; kept simple
                }
                let (m, c) = &*wake;
                let g = m.lock().unwrap();
                let (mut g, _) = c.wait_timeout(g, Duration::from_millis(2)).unwrap();
                *g = false;
            }
        };
    for (n, (label, start)) in steps.iter().enumerate() {
        let at = t0 + Duration::from_millis(n as u64 * cfg.step_ms);
        wait(at, &mut poll, &epochs, false);
        let (visible, over) = live_set(cfg, files.len(), *start, *label != "reverse");
        let set: Vec<(PathBuf, u32)> = visible
            .iter()
            .chain(over.iter())
            .map(|&i| (files[i].clone(), cfg.size))
            .collect();
        // Epoch starts when demand is issued; replace() is inside the timing.
        epochs.push(Epoch {
            label,
            start_ms: ms(Instant::now()),
            visible,
        });
        engine.replace(set);
        let _ = prev;
        prev = *start;
    }
    // Settle: wait until the last viewport is fully ready or time runs out.
    let deadline = Instant::now() + Duration::from_millis(cfg.settle_ms);
    loop {
        poll(&epochs);
        let all = epochs
            .last()
            .is_some_and(|e| e.visible.iter().all(|i| ready.borrow().contains_key(i)));
        if all || Instant::now() >= deadline {
            break;
        }
        wait(
            Instant::now() + Duration::from_millis(5),
            &mut poll,
            &epochs,
            false,
        );
    }
    let wall_ms = ms(Instant::now());
    if let Some(l) = live {
        l.lock().unwrap().finished = true;
    }
    drop(engine);
    Run {
        mode,
        workers,
        wall_ms,
        epochs,
        ready: ready.into_inner(),
    }
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[rank.min(sorted.len()) - 1]
}

struct EpochStat {
    label: &'static str,
    visible: usize,
    done: usize,
    warm: usize,
    first: f64,
    t50: f64,
    t90: f64,
    t100: f64,
    cov: [f64; 4],
}

fn epoch_stats(run: &Run, e: &Epoch, next_start: f64) -> EpochStat {
    let mut t: Vec<f64> = Vec::new();
    let mut warm = 0;
    for i in &e.visible {
        if let Some((at, _)) = run.ready.get(i) {
            // A later reverse scroll must not retroactively complete this viewport.
            if *at > next_start {
                continue;
            }
            if *at < e.start_ms {
                warm += 1;
            }
            t.push((at - e.start_ms).max(0.0));
        }
    }
    t.sort_by(f64::total_cmp);
    let n = e.visible.len().max(1) as f64;
    // Frozen denominator: the visible count at epoch start. Files that never
    // become ready count as uncovered, never as successes.
    let cov = [50.0_f64, 100.0, 250.0, 500.0].map(|ms| {
        let limit = ms.min(next_start - e.start_ms).max(0.0);
        t.iter().filter(|x| **x <= limit).count() as f64 / n
    });
    let at = |frac: f64| {
        let need = (frac * n).ceil() as usize;
        if t.len() >= need.max(1) {
            t[need.max(1) - 1]
        } else {
            f64::NAN
        }
    };
    EpochStat {
        label: e.label,
        visible: e.visible.len(),
        done: t.len(),
        warm,
        first: t.first().copied().unwrap_or(f64::NAN),
        t50: at(0.5),
        t90: at(0.9),
        t100: at(1.0),
        cov,
    }
}

#[test]
fn returning_to_a_viewport_does_not_rewrite_its_deadline() {
    let run = Run {
        mode: "serial",
        workers: 1,
        wall_ms: 300.0,
        epochs: vec![],
        ready: HashMap::from([(0, (10.0, 1)), (1, (220.0, 1))]),
    };
    let mut epoch = Epoch {
        label: "open",
        start_ms: 0.0,
        visible: vec![0, 1],
    };
    let first = epoch_stats(&run, &epoch, 100.0);
    assert_eq!(first.done, 1);
    assert!(first.t100.is_nan());
    epoch.start_ms = 200.0;
    let reverse = epoch_stats(&run, &epoch, run.wall_ms);
    assert_eq!(reverse.warm, 1);
    assert_eq!(reverse.t100, 20.0);
}

fn run_stats(run: &Run) -> Vec<EpochStat> {
    (0..run.epochs.len())
        .map(|k| {
            let next = run.epochs.get(k + 1).map_or(run.wall_ms, |e| e.start_ms);
            epoch_stats(run, &run.epochs[k], next)
        })
        .collect()
}

fn compare(cfg: &Cfg) {
    let files = list_fixture(&cfg.fixture);
    if files.len() < cfg.viewport * 4 {
        eprintln!(
            "fixture has {} files; need at least {}",
            files.len(),
            cfg.viewport * 4
        );
        std::process::exit(2);
    }
    std::fs::create_dir_all(&cfg.out).expect("out dir");
    // Balanced order: serial,parallel then parallel,serial, repeated.
    let mut order: Vec<(&'static str, usize)> = Vec::new();
    for r in 0..cfg.rounds {
        let a = ("serial", 1);
        let b = ("parallel", cfg.workers);
        if r % 2 == 0 {
            order.extend([a, b])
        } else {
            order.extend([b, a])
        }
    }
    let mut csv = std::fs::File::create(cfg.out.join("epochs.csv")).expect("csv");
    writeln!(csv, "run,mode,workers,epoch,label,visible,ready,warm,first_ms,p50_ms,p90_ms,p100_ms,cov50ms,cov100ms,cov250ms,cov500ms").unwrap();
    let mut trace = std::fs::File::create(cfg.out.join("trace.jsonl")).expect("trace");
    let mut agg: HashMap<&str, Vec<(f64, f64, f64, f64, f64)>> = HashMap::new();
    println!("# thumbbench: engine-ready latency (decode+resize+cache), NOT presentation");
    println!(
        "# fixture {} files, size {}, viewport {}, {} workers parallel",
        files.len(),
        cfg.size,
        cfg.viewport,
        cfg.workers
    );
    for (r, (mode, workers)) in order.iter().enumerate() {
        let run = run_once(cfg, &files, mode, *workers, None);
        let stats = run_stats(&run);
        for (k, s) in stats.iter().enumerate() {
            writeln!(
                csv,
                "{r},{mode},{workers},{k},{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.3},{:.3},{:.3},{:.3}",
                s.label, s.visible, s.done, s.warm, s.first, s.t50, s.t90, s.t100,
                s.cov[0], s.cov[1], s.cov[2], s.cov[3]
            )
            .unwrap();
        }
        write_trace(&mut trace, r, &run);
        let finite: Vec<f64> = stats
            .iter()
            .map(|s| s.t100)
            .filter(|x| x.is_finite())
            .collect();
        let mut sorted = finite.clone();
        sorted.sort_by(f64::total_cmp);
        let first_open = stats.first().map_or(f64::NAN, |s| s.first);
        let incomplete = stats.iter().filter(|s| s.done < s.visible).count();
        let bytes: u64 = run.ready.values().map(|v| v.1).sum();
        let thr = run.ready.len() as f64 / (run.wall_ms / 1000.0);
        println!(
            "run {r} {mode:8} w={workers:<2} first-open {first_open:7.1} ms | 100%-visible p50 {:7.1} p95 {:7.1} ms | cov250 {:.2} | incomplete epochs {incomplete} | {} ready {:.0}/s {} KiB out",
            pct(&sorted, 50.0),
            pct(&sorted, 95.0),
            stats.iter().map(|s| s.cov[2]).sum::<f64>() / stats.len() as f64,
            run.ready.len(),
            thr,
            bytes / 1024
        );
        agg.entry(mode).or_default().push((
            first_open,
            pct(&sorted, 50.0),
            pct(&sorted, 95.0),
            thr,
            incomplete as f64,
        ));
    }
    println!(
        "\nmode      rounds  first-open(med)  p50-100%  p95-100%  img/s   (engine-ready only)"
    );
    let mut medians = HashMap::new();
    for mode in ["serial", "parallel"] {
        let Some(v) = agg.get(mode) else {
            continue;
        };
        let med = |f: fn(&(f64, f64, f64, f64, f64)) -> f64| {
            let mut x: Vec<f64> = v.iter().map(f).collect();
            x.sort_by(f64::total_cmp);
            let mid = x.len() / 2;
            (x[mid] + x[(x.len() - 1) / 2]) / 2.0
        };
        let row = (med(|t| t.0), med(|t| t.1), med(|t| t.2), med(|t| t.3));
        println!(
            "{mode:9} {:6}  {:14.1}  {:8.1}  {:8.1}  {:6.0}",
            v.len(),
            row.0,
            row.1,
            row.2,
            row.3
        );
        medians.insert(mode, row);
    }
    if let (Some(s), Some(p)) = (medians.get("serial"), medians.get("parallel")) {
        let ratio = |a: f64, b: f64| {
            if a.is_finite() && b.is_finite() && b > 0.0 {
                format!("{:.2}x", a / b)
            } else {
                "n/a".to_owned()
            }
        };
        println!(
            "\nparallel speedup: first-open {}, throughput {}\n(only completed epochs contribute to 100%-visible percentiles; not a UI or Finder speedup)",
            ratio(s.0, p.0),
            ratio(p.3, s.3)
        );
    }
    println!(
        "wrote {}/epochs.csv and trace.jsonl (replay with `thumbbench replay --trace`)",
        cfg.out.display()
    );
}

fn write_trace(f: &mut std::fs::File, run_no: usize, run: &Run) {
    let head = json!({"k":"run","run":run_no,"mode":run.mode,"workers":run.workers,"wall_ms":run.wall_ms,"cols":COLS});
    writeln!(f, "{head}").unwrap();
    for e in &run.epochs {
        writeln!(
            f,
            "{}",
            json!({"k":"epoch","run":run_no,"t":e.start_ms,"label":e.label,"visible":e.visible})
        )
        .unwrap();
    }
    let mut r: Vec<_> = run.ready.iter().collect();
    r.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
    for (i, (t, _)) in r {
        writeln!(f, "{}", json!({"k":"ready","run":run_no,"t":t,"i":i})).unwrap();
    }
}

fn draw(title: &str, l: &Live, out: &mut String) {
    let done = l.done.iter().filter(|d| **d).count();
    out.push_str(&format!(
        "{title:<10} {:<8} t={:7.0} ms  visible {done:>3}/{:<3} ready total {}{}\n",
        l.label,
        l.elapsed_ms,
        l.visible.len(),
        l.ready_total,
        if l.finished {
            "  done"
        } else {
            ""
        }
    ));
    for row in l.done.chunks(COLS) {
        out.push_str("  ");
        out.extend(row.iter().map(|d| {
            if *d {
                "██"
            } else {
                "░░"
            }
        }));
        out.push('\n');
    }
}

/// Two engines at once for the eye. They share the CPU, so this is NOT a timing.
fn live(cfg: &Cfg) {
    let files = Arc::new(list_fixture(&cfg.fixture));
    if files.len() < cfg.viewport * 4 {
        eprintln!("fixture too small");
        std::process::exit(2);
    }
    let states = [
        Arc::new(Mutex::new(Live::default())),
        Arc::new(Mutex::new(Live::default())),
    ];
    let handles: Vec<_> = [("serial", 1usize), ("parallel", cfg.workers)]
        .into_iter()
        .enumerate()
        .map(|(k, (mode, w))| {
            let st = states[k].clone();
            let files = files.clone();
            let c = *cfg_copy(cfg);
            std::thread::spawn(move || run_once(&c, &files, mode, w, Some(&st)).wall_ms)
        })
        .collect();
    print!("\x1b[2J");
    loop {
        let mut s = String::from(
            "\x1b[H\x1b[2Jthumbbench live: visual only (both engines share the CPU; numbers come from `compare`)\n\n",
        );
        for (t, st) in [("serial", &states[0]), ("parallel", &states[1])] {
            draw(t, &st.lock().unwrap(), &mut s);
            s.push('\n');
        }
        print!("{s}");
        let _ = std::io::stdout().flush();
        if states.iter().all(|s| s.lock().unwrap().finished) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    for h in handles {
        let _ = h.join();
    }
}

fn cfg_copy(c: &Cfg) -> Box<Cfg> {
    Box::new(Cfg {
        fixture: c.fixture.clone(),
        workers: c.workers,
        size: c.size,
        viewport: c.viewport,
        screens: c.screens,
        step_ms: c.step_ms,
        settle_ms: c.settle_ms,
        rounds: c.rounds,
        out: c.out.clone(),
        trace: None,
        speed: c.speed,
    })
}

/// Re-draw a recorded `compare` trace in real time: the recorded timings,
/// no decoding. Shows the first serial and first parallel run side by side.
fn replay(cfg: &Cfg) {
    let path = cfg
        .trace
        .clone()
        .unwrap_or_else(|| cfg.out.join("trace.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {e}", path.display());
        std::process::exit(2)
    });
    struct R {
        mode: String,
        wall: f64,
        epochs: Vec<(f64, String, Vec<usize>)>,
        ready: Vec<(f64, usize)>,
    }
    let mut runs: Vec<R> = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let n = v["run"].as_u64().unwrap_or(0) as usize;
        match v["k"].as_str() {
            Some("run") => runs.push(R {
                mode: v["mode"].as_str().unwrap_or("").into(),
                wall: v["wall_ms"].as_f64().unwrap_or(0.0),
                epochs: vec![],
                ready: vec![],
            }),
            Some("epoch") => {
                let vis = v["visible"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_u64().map(|x| x as usize))
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(r) = runs.get_mut(n) {
                    r.epochs.push((
                        v["t"].as_f64().unwrap_or(0.0),
                        v["label"].as_str().unwrap_or("").into(),
                        vis,
                    ))
                }
            },
            Some("ready") => {
                if let Some(r) = runs.get_mut(n) {
                    r.ready.push((
                        v["t"].as_f64().unwrap_or(0.0),
                        v["i"].as_u64().unwrap_or(0) as usize,
                    ))
                }
            },
            _ => {},
        }
    }
    let pick = |m: &str| runs.iter().find(|r| r.mode == m);
    let (Some(a), Some(b)) = (pick("serial"), pick("parallel")) else {
        eprintln!("trace needs a serial and a parallel run");
        std::process::exit(2)
    };
    let end = a.wall.max(b.wall);
    let t0 = Instant::now();
    loop {
        let t = t0.elapsed().as_secs_f64() * 1000.0 * cfg.speed;
        let mut s =
            String::from("\x1b[H\x1b[2Jthumbbench replay: recorded engine-ready timings\n\n");
        for r in [a, b] {
            let k = r.epochs.iter().rposition(|e| e.0 <= t).unwrap_or(0);
            let (label, vis) = r
                .epochs
                .get(k)
                .map(|e| (e.1.clone(), e.2.clone()))
                .unwrap_or_default();
            let seen: std::collections::HashSet<usize> =
                r.ready.iter().filter(|x| x.0 <= t).map(|x| x.1).collect();
            let l = Live {
                label,
                done: vis.iter().map(|i| seen.contains(i)).collect(),
                visible: vis,
                ready_total: seen.len(),
                finished: t >= r.wall,
                elapsed_ms: t.min(r.wall),
            };
            draw(&r.mode, &l, &mut s);
            s.push('\n');
        }
        print!("{s}");
        let _ = std::io::stdout().flush();
        if t > end + 300.0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(33));
    }
}
