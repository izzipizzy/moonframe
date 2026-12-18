use {
    crate::edit::{Layout, Spec, Tone, Weight, plan},
    moonframe_core::{Direction, Node, Workspace},
    serde_json::{Value, json},
    std::{fs, path::Path},
};

#[test]
fn both_picked_requests_and_why_are_local() {
    let current = Spec::default();
    for (label, title) in [("file size", "filename"), ("message time", "subject")] {
        let why = format!("Why did the {label} disappear at 239 vs 240 pt?");
        let (answer, proposal) = plan(&current, &why, 239, Some(Path::new("unused"))).unwrap();
        assert!(proposal.is_none());
        assert!(
            answer.contains(label) && answer.contains("239 < 240") && answer.contains("hidden")
        );
        let (wide, _) = plan(&current, &why, 240, None).unwrap();
        assert!(wide.contains("inline at 240") && wide.contains("240 ≥ 240"));
        let prompt = format!(
            "Always show {label}s. Move them below the {title} when the sidebar is narrow."
        );
        let (_, Some(proposal)) = plan(&current, &prompt, 239, None).unwrap() else {
            panic!()
        };
        assert_eq!(proposal, Spec {
            layout: Layout::Adaptive,
            ..current
        });
        let (answer, _) = plan(&proposal, &why, 239, None).unwrap();
        assert!(answer.contains("below the title"));
        assert_eq!(plan(&proposal, &prompt, 239, None).unwrap().1, None);
    }
}

#[test]
fn style_edits_compose_and_invalid_prompts_do_not_guess() {
    let propose = |spec: Spec, request| plan(&spec, request, 239, None).unwrap().1.unwrap();
    let first = propose(
        Spec::default(),
        "Put the time before the title in bold accent with gap 8",
    );
    assert_eq!(first, Spec {
        layout: Layout::Before,
        weight: Weight::Bold,
        tone: Tone::Accent,
        gap: 8,
        minimum: 240
    });
    let second = propose(first, "Hide the detail below 220 pt");
    assert_eq!(propose(first, "Show file sizes from 220 points"), second);
    assert_eq!(propose(first, "Hide when narrower than 220pt"), second);
    assert_eq!(propose(first, "Stack under 220pt with gap 2"), Spec {
        layout: Layout::Adaptive,
        minimum: 220,
        gap: 2,
        ..first
    });
    assert_eq!(second, Spec {
        layout: Layout::Hide,
        minimum: 220,
        ..first
    });
    assert_eq!(
        propose(second, "Show after the filename").layout,
        Layout::Inline
    );
    assert_eq!(
        propose(second, "Stack below the title").layout,
        Layout::Below
    );
    assert_eq!(propose(second, "Hide message times").layout, Layout::Hidden);
    for request in [
        "",
        "delete this file",
        "run code before the title",
        "hide file sizes and delete this file",
        "bold or muted",
        "bold semibold",
        "before or after",
        "gap 17",
        "gap -1",
        "minimum 170",
        "minimum 421",
        "gap 2.5",
        "do not hide",
        "hide\0",
        &"x".repeat(1025),
    ] {
        assert!(plan(&first, request, 239, None).is_err(), "{request}");
    }
    assert!(plan(&first, "why", 179, None).is_err());
    assert!(plan(&first, "why", 421, None).is_err());
}

#[test]
fn form_is_exact_and_cannot_supply_code_paths_or_messages() {
    let current = Spec::default().json();
    assert_eq!(Spec::from_json(&current).unwrap(), Spec::default());
    for key in Spec::FIELDS {
        let mut short = current.clone();
        short.as_object_mut().unwrap().remove(*key);
        assert!(Spec::from_json(&short).is_err());
        for bad in [
            Value::Null,
            json!(false),
            json!({"msg":"click"}),
            json!(-1),
            json!(2.5),
            json!(u64::MAX),
            json!("\"); send \"host\" {}; --"),
            json!("../../file"),
        ] {
            let mut value = current.clone();
            value[*key] = bad;
            assert!(Spec::from_json(&value).is_err(), "{value}");
        }
    }
    for key in ["msg", "path", "code", "ticket"] {
        let mut extra = current.clone();
        extra[key] = json!("anything");
        assert!(Spec::from_json(&extra).is_err());
    }
}

fn render(spec: Spec, props: &str, name: &str, dark: bool) -> Node {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("components")).unwrap();
    fs::write(root.join(format!("components/{name}.luau")), spec.source()).unwrap();
    fs::write(
        root.join("main.luau"),
        format!(
            r#"
local line = use "{name}"
return mod {{
    init = function() return {{}} end,
    update = function(state) return state end,
    view = function()
        return line {{ title = "Title", {props} }}
    end,
}}
"#
        ),
    )
    .unwrap();
    let ws = Workspace::open(root, dark);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.shell()
        .view()
        .unwrap_or_else(|| panic!("{:?}\n{}", ws.shell().state(), spec.source()))
        .clone()
}

#[test]
fn real_components_emit_exact_children_on_both_sides_of_the_breakpoint() {
    for &word in Layout::WORDS {
        let mut json = Spec::default().json();
        json["layout"] = json!(word);
        json["weight"] = json!("semibold");
        json["tone"] = json!("accent");
        json["gap"] = json!(9);
        let spec = Spec::from_json(&json).unwrap();
        assert_eq!(spec.json(), json);
        for (name, label, dark) in [
            ("file-line", "12 KB", true),
            ("message-line", "12:01", false),
        ] {
            for width in [239, 240] {
                let props = format!("width={width}, detail=\"{label}\"");
                let Node::Stack(stack) = render(spec, &props, name, dark) else {
                    panic!()
                };
                let below = word == "below" || (word == "adaptive" && width < 240);
                let hide = word == "hidden" || (word == "hide" && width < 240);
                assert_eq!(
                    stack.direction,
                    if below {
                        Direction::Column
                    } else {
                        Direction::Row
                    }
                );
                assert!(stack.action.is_none() && stack.frame.grow);
                let mut texts = Vec::new();
                for node in &stack.children {
                    let Node::Text(text) = node else {
                        panic!("{node:?}")
                    };
                    texts.push(text.text.as_str());
                    if text.text == label {
                        assert_eq!(text.weight, Some(moonframe_core::Weight::Semibold));
                        assert_eq!(text.tone, Some(moonframe_core::Tone::Accent));
                        assert_eq!(stack.look.style.gap, Some(9.0));
                    } else {
                        assert!(text.truncate);
                    }
                }
                let expected = if hide {
                    vec!["Title"]
                } else if word == "before" {
                    vec![label, "Title"]
                } else {
                    vec!["Title", label]
                };
                assert_eq!(texts, expected, "{word} at {width}");
            }
        }
        let Node::Stack(stack) = render(spec, "width=239", "file-line", false) else {
            panic!()
        };
        assert!(matches!(&stack.children[..], [Node::Text(text)] if text.text == "Title"));
    }
}

#[test]
fn a_replay_uses_the_new_threshold_even_with_the_original_shared_decision() {
    let props = r##"width=239, detail="12 KB", decisionMinimum=240,
        decision=ui.width_decision {feature="detail",minimum=240,prop=239},
        palette={default="#ffffff",muted="#aaaaaa",accent="#ddddee"}"##;
    let old = Spec::default();
    let new = Spec {
        minimum: 220,
        tone: Tone::Default,
        ..old
    };
    let Node::Stack(before) = render(old, props, "file-line", true) else {
        panic!()
    };
    let Node::Stack(after) = render(new, props, "file-line", true) else {
        panic!()
    };
    assert!(matches!(&before.children[..], [Node::Text(_)]));
    assert!(
        matches!(&after.children[..], [Node::Text(_), Node::Text(text)]
        if text.text == "12 KB" && text.tone == Some(moonframe_core::Tone::Normal) && text.look.style.color.is_some())
    );
}
