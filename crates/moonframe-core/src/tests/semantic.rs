use crate::{
    Acting, Action, Data, ListWindow, ViewAct, ViewCause, Workspace,
    tests::{app, write},
};

fn control(ws: &Workspace, name: &str) -> crate::ViewNode {
    ws.view_tree("page", &|_| true, &|_, _| None)
        .unwrap()
        .nodes
        .into_iter()
        .find(|n| n.name == name)
        .unwrap()
}

#[test]
fn named_clicks_follow_the_target_and_reject_disabled_stale_and_ambiguous_controls() {
    let dir = app(&[(
        "page",
        r#"return mod { view = function(_, app)
        local nodes = {}
        for _, label in app.items or {} do
            table.insert(nodes, ui.button { label, msg = label, disabled = app.locked,
                semantic = { action = "file.pick", id = "folder/α:" .. label } })
        end
        return ui.column(nodes)
    end }"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    let list = |items: &[&str]| Data::List(items.iter().copied().map(Data::from).collect());
    ws.set_host("items", list(&["a", "b"]));
    let before = control(&ws, "b");
    assert_eq!(before.semantic.as_ref().unwrap().id, "folder/α:b");
    ws.set_host("items", list(&["b", "a"]));
    assert_eq!(before.reference, control(&ws, "b").reference);
    let act = |ws: &Workspace| ws.view_act("page", &|_| true, &before.reference, &ViewAct::Click);
    assert_eq!(act(&ws).unwrap(), Acting::Send {
        owner: "page".to_owned(),
        action: Action::Send {
            to: None,
            msg: Data::from("b")
        }
    });
    assert!(
        ws.view_act("page", &|_| false, &before.reference, &ViewAct::Click)
            .is_err()
    );
    ws.set_host("locked", Data::Bool(true));
    assert!(act(&ws).unwrap_err().contains("disabled"));
    ws.set_host("items", list(&["b", "b"]));
    assert!(act(&ws).unwrap_err().contains("uniquely"));
    ws.set_host("items", list(&["a"]));
    assert!(act(&ws).is_err());
}

#[test]
fn anchors_require_one_built_row_with_the_same_action_and_id() {
    let dir = app(&[(
        "page",
        r#"return mod {view=function(_, app)
        return ui.list {id="rows", count=100000, row_height=20, row=function(i)
            return ui.row { key=if i==504 then "key" else nil, msg=i,
                semantic={action=if i==502 then "edit" else "open",
                    id=if i==501 or i==502 or (i==503 and app.duplicate) then "one" else tostring(i)} }
        end}
    end}"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_list_window("page", "rows", ListWindow { start: 500, len: 4 });
    let list = ws.list("page", "rows").unwrap();
    let first = list.row_anchor(500).unwrap();
    let edit = list.row_anchor(501).unwrap();
    let keyed = list.row_anchor(503).unwrap();
    assert_eq!(keyed, crate::ListAnchor::Explicit("key".into()));
    assert_eq!(list.row_anchor(499), None);
    assert_eq!(list.row_anchor(504), None);
    assert_eq!(list.anchor_index(&first), Some(500));
    ws.set_host("duplicate", Data::Bool(true));
    let list = ws.list("page", "rows").unwrap();
    assert_eq!(list.anchor_index(&first), None);
    assert_eq!(list.row_anchor(502), None);
    assert_eq!(list.anchor_index(&edit), Some(501));
    assert_eq!(list.anchor_index(&keyed), Some(503));
    ws.set_list_window("page", "rows", ListWindow { start: 800, len: 4 });
    assert_eq!(ws.list("page", "rows").unwrap().anchor_index(&edit), None);
    assert!(ws.problems().is_empty());
}

#[test]
fn invalid_metadata_is_diagnosed_at_the_control() {
    for invalid in [
        r#"msg="x", semantic={id="",action="pick"}"#,
        r#"msg="x", semantic={id="x",action="pick:other"}"#,
        r#"msg="x", semantic={id="x"}"#,
        r#"semantic={id="x",action="pick"}"#,
    ] {
        let source = format!(
            r#"return mod {{view=function() return ui.column {{ui.row {{ {invalid} }} }} end}}"#
        );
        let dir = app(&[("page", &source)]);
        let ws = Workspace::open(dir.path(), false);
        assert!(
            crate::tests::broken(&ws, "page").contains("semantic"),
            "{invalid}"
        );
    }
}

#[test]
fn cache_explanations_use_the_previous_reads_and_survive_cache_hits() {
    let dir = app(&[(
        "page",
        r#"return mod {
        update=function() end,
        view=function(_, app)
            if app.switch then return ui.text(app.other or "off") end
            return ui.text(app.label or "none")
        end
    }"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    let cause = |ws: &Workspace| ws.slot("page").unwrap().view_cause().cloned().unwrap();
    assert_eq!(cause(&ws), ViewCause::First);
    ws.set_host("switch", Data::Bool(true));
    let switched = cause(&ws);
    assert!(matches!(&switched, ViewCause::App{key,..} if key=="switch"));
    ws.set_host("label", Data::from("not read"));
    assert_eq!(cause(&ws), switched);
    assert_eq!(ws.view_snapshot("page").unwrap().cause, Some(switched));
    assert!(ws.view_context_for("page", Some("untrusted")).is_none());
    ws.clear_host("switch", None);
    assert!(matches!(cause(&ws), ViewCause::App{key,..} if key=="switch"));
    ws.send("page", "page", Data::Nil);
    assert_eq!(cause(&ws), ViewCause::Update);
    ws.reload();
    assert_eq!(cause(&ws), ViewCause::Load);
}

#[test]
fn real_explorer_filters_nested_rows_and_rejects_a_reused_project_path() {
    let dir = app(&[(
        "page",
        include_str!("../../../../app/mods/explorer/main.luau"),
    )]);
    write(
        dir.path(),
        "components/file-icon.luau",
        include_str!("../../../../app/components/file-icon.luau"),
    );
    let mut ws = Workspace::open(dir.path(), false);
    let entry = |name: &str, folder| {
        Data::map([
            ("dir", Data::Bool(folder)),
            ("name", Data::from(name)),
            ("ignored", Data::Bool(false)),
        ])
    };
    let listing = |root: &str| {
        Data::map([
            ("root", Data::from("repo")),
            ("path", Data::from(root)),
            ("available", Data::Bool(true)),
            (
                "dirs",
                Data::map([
                    (
                        "",
                        Data::List(vec![entry("src", true), entry("lib.rs", false)]),
                    ),
                    (
                        "src",
                        Data::List(vec![entry("lib.rs", false), entry("test.rs", false)]),
                    ),
                ]),
            ),
        ])
    };
    ws.set_host("files", listing("/one"));
    let folder = control(&ws, "src");
    let Acting::Send { owner, action } = ws
        .view_act("page", &|_| true, &folder.reference, &ViewAct::Click)
        .unwrap()
    else {
        panic!()
    };
    ws.dispatch(&owner, &action);
    assert_eq!(ws.take_outbox()[0].2.get("open"), Some(&Data::from("src")));
    let nested = control(&ws, "src/lib.rs");
    assert_ne!(nested.reference, control(&ws, "lib.rs").reference);
    assert!(
        ws.view_act("page", &|_| true, &folder.reference, &ViewAct::Click)
            .is_err()
    );
    ws.send(
        "page",
        "page",
        Data::map([("filter", Data::Bool(true)), ("value", Data::from("LIB."))]),
    );
    assert!(control(&ws, "src/lib.rs").selected);
    assert!(!control(&ws, "lib.rs").selected);
    ws.send("page", "page", Data::map([("move", Data::Integer(2))]));
    assert!(control(&ws, "lib.rs").selected);
    ws.set_host("files", listing("/two"));
    assert!(
        ws.view_act("page", &|_| true, &nested.reference, &ViewAct::Click)
            .is_err()
    );
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

#[test]
fn list_refresh_is_distinct_from_full_evaluation() {
    let dir = app(&[(
        "page",
        r#"return mod {view=function()
        return ui.list {id="rows",count=500,row_height=20,row=function(i) return ui.text(tostring(i)) end}
    end}"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    let before = ws.views_run();
    assert!(ws.set_list_window("page", "rows", ListWindow {
        start: 200,
        len: 20
    }));
    assert_eq!(ws.views_run(), before);
    assert_eq!(
        ws.slot("page").unwrap().view_cause(),
        Some(&ViewCause::Rows)
    );
}

#[test]
fn tracing_is_scoped_bounded_and_observes_failed_draws_without_waking_views() {
    use crate::ViewWork;
    let dir = app(&[(
        "page",
        r#"return mod {
        update=function(_, msg) return msg end,
        view=function(state,app)
            if app.fail then error("broken view") end
            return ui.text(tostring(state))
        end
    }"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    let before = ws.views_run();
    assert!(!ws.trace_view("missing", true));
    assert!(ws.trace_view("page", true));
    ws.set_host("unread", Data::Bool(true));
    assert_eq!(ws.views_run(), before);
    assert_eq!(ws.slot("page").unwrap().view_history().count(), 0);
    for n in 0..70 {
        ws.send("page", "page", Data::Integer(n));
    }
    let history = ws.slot("page").unwrap().view_history().collect::<Vec<_>>();
    assert_eq!(history.len(), 128);
    assert!(
        history
            .as_chunks::<2>()
            .0
            .iter()
            .all(|pair| pair[0].work == ViewWork::Update
                && pair[1].work == ViewWork::Draw(ViewCause::Update)
                && pair[0].succeeded
                && pair[1].succeeded)
    );
    ws.set_host("fail", Data::Bool(true));
    let failed = ws.slot("page").unwrap().view_history().last().unwrap();
    assert!(!failed.succeeded);
    assert!(matches!(&failed.work,ViewWork::Draw(ViewCause::App{key,..}) if key=="fail"));
    assert!(ws.trace_view("page", false));
    assert_eq!(ws.slot("page").unwrap().view_history().count(), 0);
}

#[test]
fn real_layout_picker_actions_publish_the_choice_and_trace_only_the_owner() {
    let dir = app(&[
        (
            "looks",
            include_str!("../../../../app/mods/looks/main.luau"),
        ),
        (
            "other",
            "return mod { view=function() return ui.text 'other' end }",
        ),
    ]);
    write(
        dir.path(),
        "components/tabs.luau",
        include_str!("../../../../app/components/tabs.luau"),
    );
    let mut ws = Workspace::open(dir.path(), false);
    assert!(ws.trace_view("looks", true));
    for (key, choice) in [("tabs", "curved"), ("layout", "joined")] {
        let target = crate::SemanticAction {
            action: format!("looks.{key}"),
            id: choice.into(),
        };
        let reference = target.reference("looks");
        let Acting::Send { owner, action } = ws
            .view_act(
                "looks",
                &|name| name == "looks",
                &reference,
                &ViewAct::Click,
            )
            .unwrap()
        else {
            panic!("expected an ordinary message")
        };
        ws.dispatch(&owner, &action);
        assert_eq!(
            ws.topic("looks").unwrap().get(key),
            Some(&Data::from(choice))
        );
        let tree = ws.view_tree("looks", &|_| true, &|_, _| None).unwrap();
        assert!(
            tree.nodes
                .iter()
                .any(|node| node.reference == reference && node.selected)
        );
    }
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert_eq!(
        ws.slot("looks")
            .unwrap()
            .view_history()
            .filter(|sample| sample.work == crate::ViewWork::Update)
            .count(),
        2
    );
    assert_eq!(ws.slot("other").unwrap().view_history().count(), 0);
}

#[test]
fn loaded_components_follow_each_vm_including_dynamic_and_nested_uses() {
    let dir = app(&[
        (
            "page",
            r#"return mod { view = function(_, app)
            if app.which then return use(app.which)({}) end
            return ui.text "empty"
        end }"#,
        ),
        (
            "other",
            r#"local leaf = use "leaf"
            return mod { view = function() return leaf({}) end }"#,
        ),
    ]);
    write(
        dir.path(),
        "components/leaf.luau",
        r#"return component { build = function() return ui.text "leaf" end }"#,
    );
    write(
        dir.path(),
        "components/parent.luau",
        r#"local leaf = use "leaf"
            return component { build = function() return leaf({}) end }"#,
    );
    let mut ws = Workspace::open(dir.path(), false);
    let loaded = |ws: &Workspace, owner: &str| ws.slot(owner).unwrap().loaded_components().unwrap();
    assert!(loaded(&ws, "page").is_empty());
    ws.trace_view("page", true);
    ws.set_host("which", Data::from("parent"));
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let work = ws.slot("page").unwrap().view_history().count();
    assert_eq!(loaded(&ws, "page"), ["leaf", "parent"]);
    assert_eq!(loaded(&ws, "other"), ["leaf"]);
    assert_eq!(ws.slot("page").unwrap().view_history().count(), work);
    ws.clear_host("which", None);
    assert_eq!(loaded(&ws, "page"), ["leaf", "parent"]);
    ws.reload();
    assert!(loaded(&ws, "page").is_empty());
}

#[test]
fn conversation_selection_survives_reorder_and_refuses_an_offscreen_target() {
    use {
        crate::{AppLayer, Roots, SemanticAction},
        std::path::Path,
    };
    let dir = app(&[(
        "inbox",
        r#"
        local conversations = use "conversation-list"
        return mod {
            update=function(_,msg) return msg.pick end,
            view=function(state, app)
                return conversations { list_id="threads", conversations=app.items or {},
                    action="inbox.open", event="pick", selected=state }
            end
        }"#,
    )]);
    let roots = Roots::bundled(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        vec![],
        AppLayer {
            path: dir.path().to_owned(),
            keep: vec![],
        },
    );
    let mut ws =
        Workspace::open_for_window(roots, false, None, [("messaging".to_owned(), true)].into());
    let mut items: Vec<_> = (1..=10_000)
        .map(|i| {
            Data::map([
                ("id", Data::String(format!("thread/{i}"))),
                ("name", Data::from("Same name")),
            ])
        })
        .collect();
    ws.trace_view("inbox", true);
    ws.set_host("items", Data::List(items.clone()));
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert_eq!(ws.list("inbox", "threads").unwrap().count, 10_000);
    let reference = SemanticAction {
        action: "inbox.open".into(),
        id: "thread/10000".into(),
    }
    .reference("inbox");
    let click = |ws: &Workspace| ws.view_act("inbox", &|_| true, &reference, &ViewAct::Click);
    assert!(click(&ws).is_err());
    ws.set_list_window("inbox", "threads", ListWindow {
        start: 9990,
        len: 10,
    });
    assert_eq!(
        ws.slot("inbox").unwrap().view_cause(),
        Some(&ViewCause::Rows)
    );
    let Acting::Send { owner, action } = click(&ws).unwrap() else {
        panic!("expected click")
    };
    ws.dispatch(&owner, &action);
    items.swap(9999, 9990);
    ws.set_host("items", Data::List(items));
    let tree = ws.view_tree("inbox", &|_| true, &|_, _| None).unwrap();
    let list = tree.nodes.iter().find_map(|n| n.list.as_deref()).unwrap();
    assert_eq!(list.count, 10_000);
    assert_eq!(list.requested, ListWindow {
        start: 9990,
        len: 10
    });
    assert_eq!(list.built, list.requested);
    let named = tree
        .nodes
        .iter()
        .filter(|node| node.semantic.is_some())
        .collect::<Vec<_>>();
    assert_eq!(named[0].reference, reference);
    assert!(named[0].selected);
    assert!(click(&ws).is_ok());
    ws.set_host("items", Data::List(vec![]));
    assert!(click(&ws).is_err());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

#[test]
fn provider_revision_explains_a_draw_without_busting_equal_data() {
    let revision = |n| {
        Some(crate::perf::ProviderRevision {
            request: n,
            generation: n + 1,
        })
    };
    let dir = app(&[(
        "page",
        r#"return mod {
        view=function(_, app) return ui.text(app.answer or "loading") end
    }"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    assert!(ws.trace_view("page", true));
    ws.set_host_revision("answer", Data::from("first"), revision(15));
    let draws = ws.views_run();
    ws.set_host_revision("answer", Data::from("first"), revision(17));
    assert_eq!(ws.views_run(), draws);
    assert_eq!(ws.host_revision("answer"), revision(17));
    assert_eq!(
        ws.slot("page")
            .unwrap()
            .drawn_input("answer")
            .map(|input| input.revision),
        revision(15)
    );
    let revisions = || {
        ws.slot("page")
            .unwrap()
            .view_history()
            .map(|sample| sample.source_revision)
            .collect::<Vec<_>>()
    };
    assert_eq!(revisions(), [revision(15)]);
    ws.set_host("answer", Data::from("ordinary"));
    assert_eq!(ws.host_revision("answer"), None);
    assert_eq!(
        ws.slot("page")
            .unwrap()
            .drawn_input("answer")
            .map(|input| input.revision),
        None
    );
    assert_eq!(
        ws.slot("page")
            .unwrap()
            .view_history()
            .last()
            .unwrap()
            .source_revision,
        None
    );
    ws.set_host_revision("answer", Data::from("new worker"), revision(1));
    ws.clear_host("answer", None);
    assert_eq!(ws.host_revision("answer"), None);
    assert_eq!(
        ws.slot("page")
            .unwrap()
            .drawn_input("answer")
            .map(|input| input.revision),
        None
    );
    assert!(ws.problems().is_empty());
}

#[test]
fn traced_inputs_belong_to_the_built_view_across_window_refills_and_failures() {
    let dir = app(&[
        (
            "inbox",
            r#"return mod {
            update=function(_, msg) return msg end,
            view=function(state, app)
                if state == "fail" then error("bad view") end
                local label = if state == "switch" then app.right else app.left
                local suffix = app.suffix or ""
                return ui.list { id="rows", count=500, row_height=20,
                    row=function(i) return ui.text((label or "") .. i .. suffix) end }
            end
        }"#,
        ),
        (
            "other",
            r#"return mod {view=function(_, app)
            return ui.text(app.left or "loading")
        end}"#,
        ),
    ]);
    let mut ws = Workspace::open(dir.path(), false);
    let revision = |request| {
        Some(crate::perf::ProviderRevision {
            request,
            generation: request,
        })
    };
    let drawn = |ws: &Workspace, key: &str| {
        ws.slot("inbox")
            .unwrap()
            .drawn_input(key)
            .map(|input| input.revision)
    };
    ws.set_host_revision("left", Data::from("a"), revision(1));
    ws.set_host_revision("right", Data::from("b"), revision(2));
    assert!(ws.trace_view("inbox", true));
    assert_eq!(drawn(&ws, "left"), None, "no retroactive attribution");
    ws.set_host_revision("suffix", Data::from("!"), revision(3));
    assert_eq!(drawn(&ws, "left"), revision(1));
    assert_eq!(drawn(&ws, "suffix"), revision(3));
    assert_eq!(drawn(&ws, "right"), None);
    assert_eq!(
        ws.slot("other")
            .unwrap()
            .drawn_input("left")
            .map(|input| input.revision),
        None
    );
    ws.set_host_revision("left", Data::from("a"), revision(4));
    let before = ws.views_run();
    assert!(ws.set_list_window("inbox", "rows", ListWindow {
        start: 200,
        len: 10
    }));
    assert_eq!(ws.views_run(), before);
    assert_eq!(drawn(&ws, "left"), revision(1));
    ws.send("inbox", "inbox", Data::from("switch"));
    assert_eq!(drawn(&ws, "left"), None);
    assert_eq!(drawn(&ws, "right"), revision(2));
    ws.send("inbox", "inbox", Data::from("fail"));
    assert!(ws.slot("inbox").unwrap().error().is_some());
    assert_eq!(drawn(&ws, "right"), None);
    ws.send("inbox", "inbox", Data::from("recover"));
    assert_eq!(drawn(&ws, "left"), revision(4));
    assert!(ws.trace_view("inbox", false));
    assert_eq!(drawn(&ws, "left"), None);
}
