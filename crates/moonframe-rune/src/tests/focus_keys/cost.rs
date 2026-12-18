//! Compare the same visible update via the mod fallback and focused stack.
//! Run this test with --nocapture in both builds. Keep the adapter as the only variable.
use {
    crate::tests::{
        FRAME,
        focus_keys::{click, event},
        folder, open, shows,
    },
    moonframe_core::{Data, SHELL},
    rune::Key,
    std::time::Instant,
};

const COUNTER: &str = r#"
return mod {
    keys = { right = "mod" },
    init = function() return { odd = false } end,
    update = function(state, msg)
        state.route = msg
        state.odd = not state.odd
    end,
    view = function(state)
        return ui.column {
            keys = { right = "stack" },
            ui.text { "Focus here" },
            ui.text { if state.odd then "Odd" else "Even" },
        }
    end,
}
"#;

#[test]
fn key_and_repaint() {
    let dir = folder(COUNTER);
    let mut counter = open(dir.path());
    counter.on_key = Some(crate::on_key);
    counter.poll = Some(crate::poll);
    click(&mut counter, "Focus here");
    let demo = folder(include_str!(
        "../../../../../app/components/demos/tabs.luau"
    ));
    let mut tabs = open(demo.path());
    tabs.poll = Some(crate::poll);
    let mut samples = Vec::new();
    for i in 0..40 {
        let before = counter.stats.commits;
        let key = event(Key::Right);
        let start = Instant::now();
        counter.key(key);
        counter.frame(FRAME);
        let key_ns = start.elapsed().as_nanos();
        let key_commits = counter.stats.commits - before;
        assert!(key_commits > 0);
        assert!(shows(
            &counter,
            if i % 2 == 0 {
                "Odd"
            } else {
                "Even"
            }
        ));
        assert!(counter.instances.iter().any(rune::compose::is_glyph));

        let before = tabs.stats.commits;
        tabs.invalidate();
        let start = Instant::now();
        tabs.frame(FRAME);
        let repaint_ns = start.elapsed().as_nanos();
        let tab_commits = tabs.stats.commits - before;
        assert!(tab_commits > 0);
        assert!(shows(&tabs, "4 tabs open"));
        assert!(tabs.instances.iter().any(rune::compose::is_glyph));
        if i >= 8 {
            samples.push([key_ns, repaint_ns, key_commits as u128, tab_commits as u128]);
        }
    }
    let state = counter
        .state
        .workspace()
        .slot(SHELL)
        .unwrap()
        .state()
        .unwrap()
        .unwrap();
    let route = state.get("route").and_then(Data::as_str).unwrap();
    println!("stack_samples {route} {samples:?}");
}
