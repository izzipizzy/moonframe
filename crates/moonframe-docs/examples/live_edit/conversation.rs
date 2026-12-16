//! Two owners share a component and row IDs, but have distinct feeds and selections.
use {
    crate::{Edit, Preview, Result, select},
    moonframe_core::{Data, Node, Workspace},
    serde_json::{Value, json},
    std::fs,
};

const FILE: &str = "components/conversation-list.luau";
const SOURCE: &str = include_str!("../../../../app/components/conversation-list.luau");
const BEFORE: &str = r#"preview = "Draft: " .. preview"#;
const AFTER: &str = r#"preview = "Unsent draft""#;
const OWNERS: [(&str, &str); 2] = [("left", "a"), ("right", "b")];

fn feed(first: &str, other: &str, draft: bool) -> Data {
    Data::List(vec![
        Data::map([
            ("id", Data::from("a")),
            ("name", Data::from("Ari")),
            ("preview", Data::from(first)),
            ("draft", Data::Bool(draft)),
        ]),
        Data::map([
            ("id", Data::from("b")),
            ("name", Data::from("Bea")),
            ("preview", Data::from(other)),
            ("mine", Data::Bool(true)),
        ]),
    ])
}

fn open(source: &str) -> Result<Preview> {
    let root = tempfile::tempdir()?;
    let path = root.path();
    fs::write(
        path.join("main.luau"),
        r#"return mod {
        view = function() return ui.row { ui.mount "left", ui.mount "right" } end
    }"#,
    )?;
    for (owner, _) in OWNERS {
        let dir = path.join("mods").join(owner);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("main.luau"),
            include_str!("owner.luau").replace("TOPIC", owner),
        )?;
    }
    fs::create_dir(path.join("components"))?;
    fs::write(path.join(FILE), source)?;
    fs::write(
        path.join("components/avatar.luau"),
        include_str!("../../../../app/components/avatar.luau"),
    )?;
    fs::write(
        path.join("components/count-bubble.luau"),
        include_str!("../../../../app/components/count-bubble.luau"),
    )?;
    let mut ws =
        Workspace::open_for_window(path, false, None, [("messaging".to_owned(), true)].into());
    ws.set_host("left", feed("Meet at nine", "On my way", true));
    ws.set_host("right", feed("Bring lunch", "See you", false));
    let [(owner, id), (peer, other)] = OWNERS;
    let target = select(&mut ws, owner, "inbox.open", id)?;
    select(&mut ws, peer, "inbox.open", other)?;
    let live = Preview::new(root, ws, owner, target);
    let expected =
        OWNERS.map(|(owner, id)| json!({"target":owner,"sender":owner,"message":{"open":id}}));
    if live.effects != expected {
        return Err("wrong or duplicate provider requests".into());
    }
    Ok(live)
}

fn snippet(node: &Node) -> Option<&str> {
    match node {
        Node::Text(text)
            if text.look.class.iter().any(|c| {
                matches!(
                    c.as_str(),
                    "conversation-list-draft" | "conversation-list-preview"
                )
            }) =>
        {
            Some(&text.text)
        },
        Node::Stack(stack) => stack.children.iter().find_map(snippet),
        _ => None,
    }
}

fn sample(live: &mut Preview) -> Result<Value> {
    if let Some((owner, problem)) = live.ws.problems().first() {
        return Err(format!("{owner}: {problem}").into());
    }
    if live.ws.has_outgoing() {
        return Err("unexpected inbox effect".into());
    }
    let mut result = json!({});
    for (owner, selected) in OWNERS {
        let list = live.ws.list(owner, "threads").ok_or("missing inbox")?;
        let [a, b] = list.rows.as_slice() else {
            return Err("unexpected conversation rows".into());
        };
        for (node, id) in [(a, "a"), (b, "b")] {
            let target = node.semantic_action().ok_or("missing action")?;
            if target.action != "inbox.open"
                || target.id != id
                || !matches!(node, Node::Stack(row) if row.selected == (id == selected))
            {
                return Err(format!("{owner} lost identity or selection").into());
            }
        }
        result[owner] = json!([snippet(a), snippet(b)]);
    }
    Ok(result)
}

fn run(live: &mut Preview, candidate: &str) -> Result<(Value, Preview)> {
    let expected = |draft: &str| {
        json!({
            "left": [draft, "You: On my way"],
            "right": ["Bring lunch", "You: See you"]
        })
    };
    Edit {
        grants: &[
            moonframe_core::CaptureGrant {
                owner: "left",
                inputs: &["left"],
            },
            moonframe_core::CaptureGrant {
                owner: "right",
                inputs: &["right"],
            },
        ],
        file: FILE,
        original: SOURCE,
        candidate,
    }
    .run(live, open, sample, [
        expected("Draft: Meet at nine"),
        expected("Unsent draft"),
    ])
}

pub(crate) fn cycle() -> Result<Value> {
    if SOURCE.matches(BEFORE).count() != 1 {
        return Err("expected a unique draft rule".into());
    }
    let mut live = open(SOURCE)?;
    let explanation = live.explain(true)?;
    let selected = OWNERS
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let (snippets, isolated) = run(&mut live, &SOURCE.replace(BEFORE, AFTER))?;
    Ok(json!({
        "owner":live.owner, "action":live.target.action, "selected_by_owner":selected,
        "explanation":explanation, "change":{"file":FILE,"from":BEFORE,"to":AFTER},
        "intercepted":{"live":live.effects,"preview":isolated.effects,"reload_and_undo":[]},
        "snippets":snippets, "stale_action_rejected_after_apply_and_undo":true
    }))
}

#[cfg(test)]
mod tests {
    use {
        crate::{
            Result,
            conversation::{AFTER, BEFORE, FILE, SOURCE, cycle, feed, open, run, sample},
        },
        moonframe_core::Data,
        std::fs,
    };

    #[test]
    fn both_inboxes_keep_selection_and_only_drafts_change() -> Result<()> {
        let report = cycle()?;
        let explanation = &report["explanation"];
        assert_eq!(explanation["observed"]["reads"][0], "left");
        assert_eq!(
            explanation["declared"]["classes"][0],
            "conversation-list-row"
        );
        assert_eq!(explanation["observed"]["last_event"]["kind"], "draw");
        assert_eq!(
            report["intercepted"]["live"],
            report["intercepted"]["preview"]
        );
        Ok(())
    }

    #[test]
    fn invalid_and_noop_candidates_preserve_source_and_both_owners() -> Result<()> {
        let mut live = open(SOURCE)?;
        let before = sample(&mut live)?;
        let revision = live.revision()?;
        for candidate in ["return {", SOURCE] {
            assert!(run(&mut live, candidate).is_err());
            assert_eq!(live.revision()?, revision);
            assert_eq!(fs::read_to_string(live.root.path().join(FILE))?, SOURCE);
            assert_eq!(sample(&mut live)?, before);
        }
        Ok(())
    }

    #[test]
    fn capture_catches_live_only_inputs_before_the_first_reload() -> Result<()> {
        let mut live = open(SOURCE)?;
        // The original draft branch ignores mine, so both baselines still agree.
        let Data::List(mut rows) = feed("Meet at nine", "On my way", true) else {
            panic!()
        };
        let Data::Map(first) = &mut rows[0] else {
            panic!()
        };
        first.insert("mine".into(), Data::Bool(true));
        live.ws.set_host("left", Data::List(rows));
        let before = sample(&mut live)?;
        let file = live.root.path().join(FILE);
        let revision = live.revision()?;
        for (expression, expected) in [
            (
                r#"preview = if item.mine then preview else "Unsent draft""#,
                "candidate disagrees with captured inputs",
            ),
            (
                r#"preview = if item.mine then error("live only") else "Unsent draft""#,
                "replay",
            ),
        ] {
            let result = run(&mut live, &SOURCE.replace(BEFORE, expression));
            let Err(error) = result else {
                panic!("expected {expected}")
            };
            assert!(error.to_string().contains(expected), "{error}");
            assert_eq!(live.revision()?, revision);
            assert_eq!(fs::read_to_string(&file)?, SOURCE);
            assert_eq!(sample(&mut live)?, before);
        }
        Ok(())
    }

    #[test]
    fn intervening_edit_is_never_overwritten() -> Result<()> {
        let mut live = open(SOURCE)?;
        let file = live.root.path().join(FILE);
        let before = sample(&mut live)?;
        fs::write(&file, "-- concurrent change")?;
        let result = run(&mut live, &SOURCE.replace(BEFORE, AFTER));
        assert!(matches!(result, Err(e) if e.to_string().contains("unexpected source revision")));
        assert_eq!(fs::read_to_string(file)?, "-- concurrent change");
        assert_eq!(sample(&mut live)?, before);
        Ok(())
    }
}
