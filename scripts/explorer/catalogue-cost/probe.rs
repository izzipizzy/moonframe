//! Host-only probe. Build in the scratch tree prepared by prepare.py.
use {
    moonframe_core::{AppLayer, Roots, Workspace},
    std::{env, path::PathBuf, time::Instant},
};

fn main() {
    let root = PathBuf::from(env::args_os().nth(1).unwrap());
    let roots = Roots::bundled(root.join("toolbox"), vec![], AppLayer {
        path: root.join("minimal"),
        keep: vec![],
    });
    let started = Instant::now();
    let mut ws =
        Workspace::open_for_window(roots, false, None, [("messaging".into(), true)].into());
    let open = started.elapsed().as_nanos();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let n = ws.components().len();
    assert!(n > 200);
    assert!(ws.components().iter().all(|c| c.preview.is_ok()));
    let started = Instant::now();
    ws.reload();
    let reload = started.elapsed().as_nanos();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let started = Instant::now();
    ws.show_demos(true);
    let gallery = started.elapsed().as_nanos();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    println!("total,{n},{open},{reload},{gallery}");
}
