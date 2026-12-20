#[test]
fn five_owners_return_in_input_order_and_fail_closed_on_either_half() {
    let source = |id: &str| {
        format!(
            r#"local leaf = use "leaf"
        return mod {{
            init = function() return {{label="{id}"}} end,
            update = function(s) s.label = "changed" end,
            view = function(s) return leaf {{value=s.label, touch=function() s.label="bad" end}} end,
        }}"#
        )
    };
    let (dir, mut ws) = open(
        r#"return mod { view=function() return ui.column {
            ui.mount "a", ui.mount "b", ui.mount "c", ui.mount "d", ui.mount "e"
        } end }"#,
        &[
            ("a", &source("a")),
            ("b", &source("b")),
            ("c", &source("c")),
            ("d", &source("d")),
            ("e", &source("e")),
        ],
    );
    let draws = ["d", "c", "a", "e", "b"].map(|owner| {
        let grant = CaptureGrant { owner, inputs: &[] };
        let revision = ws.component_revision(owner, grant).unwrap();
        capture(&ws, (grant, revision))
    });
    let evidence = draws.each_ref().map(|(draw, grant)| (draw, *grant));
    let next = LEAF.replace("ui.text(", r#"ui.text("next " .. "#);
    assert_eq!(
        ws.prepare_component_change("leaf", LEAF, &next, &evidence[..4])
            .err(),
        Some(CaptureError::Denied)
    );
    let run = |text: &str| {
        ws.prepare_component_change("leaf", LEAF, text, &evidence)
            .unwrap()
            .run()
    };
    let views = run(&next).unwrap();
    assert_eq!(views.len(), evidence.len());
    for ((_, grant), (original, candidate)) in evidence.iter().zip(views) {
        assert_eq!(ws.slot(grant.owner).unwrap().view(), Some(&original));
        assert!(
            matches!(candidate, crate::Node::Text(t) if t.text==format!("next {}",grant.owner))
        );
    }
    let bad = |early: &str| {
        format!(
            r#"return component {{
        build=function(p)
            if p.value=="d" then {early} end
            if p.value=="b" then error("later failed") end
            return ui.text(p.value)
        end,
    }}"#
        )
    };
    assert_eq!(run(&bad("")).err(), Some(CaptureError::Replay));
    assert_eq!(
        run(&bad("p.touch()")).err(),
        Some(CaptureError::Unsupported)
    );
    ws.send("b", "b", Data::Nil);
    assert_eq!(
        ws.checked_component_path("leaf", LEAF, &evidence).err(),
        Some(CaptureError::Stale)
    );
    drop(dir);
}
