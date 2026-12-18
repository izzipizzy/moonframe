use super::*;

#[test]
fn persistence_observes_in_place_changes_during_view() {
    let dir = app(&[(
        "counter",
        r#"return mod {
        init = function() return { n = 0 } end,
        view = function(state, app)
            state.n = app.number or 0
            return ui.text(tostring(state.n))
        end,
    }"#,
    )]);
    let memory = Memory::default();
    let mut w = Workspace::open_with(dir.path(), false, Some(Box::new(memory.clone())));
    w.set_host("number", Data::Integer(4));
    assert_eq!(
        memory.0.borrow().0["mod:counter"].get("n"),
        Some(&Data::Integer(4))
    );
}

#[test]
#[ignore = "manual measurement of provider updates with unrelated persisted modules"]
fn idle_publication_cost() {
    let dir = app(&[]);
    for i in 0..32 {
        write(
            dir.path(),
            &format!("mods/count-{i}/main.luau"),
            r#"return mod {
            init = function() return { rows = table.create(100, 'example') } end,
            view = function(state) return ui.text(tostring(#state.rows)) end,
        }"#,
        );
    }
    let memory = Memory::default();
    let mut w = Workspace::open_with(dir.path(), false, Some(Box::new(memory.clone())));
    assert!(w.problems().is_empty());
    let saves = memory.0.borrow().1;
    assert!(saves >= 32);
    let started = std::time::Instant::now();
    for n in 0..300 {
        assert_eq!(w.set_host("unused", Data::Integer(n)), 0);
    }
    eprintln!("300 unrelated publications: {:?}", started.elapsed());
    assert_eq!(memory.0.borrow().1, saves);
}
