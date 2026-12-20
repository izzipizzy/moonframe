//! Common assertions for native input sent to the shipped demo.
use moonframe_core::{Data, SHELL, ViewWork, Workspace};

pub const DEMO: &str = include_str!("../../../app/components/demos/tabs.luau");
pub const INITIAL: &[&str] = &["api", "docs", "forge", "notes"];
pub const ROTATED: &[&str] = &["docs", "forge", "notes", "api"];

/// Check both delivery and effect. A lost shortcut would also leave a pin in place.
pub fn check(ws: &Workspace, order: &[&str], selected: &str, updates: usize) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let slot = ws.slot(SHELL).unwrap();
    let state = slot.state().unwrap().unwrap();
    let Some(Data::List(tabs)) = state.get("tabs") else {
        panic!("missing tabs");
    };
    let ids: Vec<_> = tabs
        .iter()
        .map(|t| t.get("id").and_then(Data::as_str).unwrap())
        .collect();
    assert_eq!(ids, order);
    assert_eq!(state.get("selected").and_then(Data::as_str), Some(selected));
    let api = tabs
        .iter()
        .find(|t| t.get("id").and_then(Data::as_str) == Some("api"))
        .unwrap();
    assert_eq!(api.get("pinned"), Some(&Data::Bool(true)));
    let delivered = slot
        .view_history()
        .filter(|s| s.work == ViewWork::Update && s.succeeded)
        .count();
    assert_eq!(delivered, updates, "successful updates after input");
}
