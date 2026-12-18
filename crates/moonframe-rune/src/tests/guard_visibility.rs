//! Join a renderer-stamped target, guard and two independent geometry reads.
use {
    crate::{
        Ui, poll,
        tests::{FRAME, folder, shows},
        view,
    },
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, CaptureGrant, CapturePicker, Data, SHELL,
        SemanticAction,
    },
    moonframe_providers::to_json,
    rune::{
        Env, Runtime,
        accesskit::{Action, Role},
    },
    serde_json::{Value, json},
    std::{cell::Cell, rc::Rc},
};

const READ: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Read,
};

// Both buttons have the same name. Only the second one carries the action.
// Connecting leaves the ancestor's clip in place.
const SOURCE: &str = include_str!("../../../moonframe-core/fixtures/guard-visibility.luau");

fn target() -> SemanticAction {
    SemanticAction {
        action: "sync".into(),
        id: "project".into(),
    }
}

struct Window {
    runtime: Runtime<Ui>,
    frame: usize,
}

struct Draw {
    key: String,
    revision: String,
    evidence: Value,
}

impl Window {
    fn advance(&mut self) {
        self.runtime.frame(FRAME);
        self.frame += 1;
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.advance();
        }
    }

    fn stamp(&self) -> (String, String) {
        let crumbs = self.runtime.state.crumbs.borrow();
        let mut hits = crumbs.iter().filter_map(|(key, crumb)| {
            let (revision, action) = crumb.picked_action.as_deref()?;
            (crumb.owner == SHELL && crumb.element == "ui.button" && action == &target())
                .then(|| (key.clone(), revision.clone()))
        });
        let hit = hits.next().expect("renderer-stamped button");
        assert!(hits.next().is_none());
        hit
    }

    fn inspect(&mut self, online: bool) -> Draw {
        let saved = Rc::new(Cell::new(None));
        let result = saved.clone();
        self.runtime.update(|ui, _| {
            ui.workspace_mut().arm_capture(
                CapturePicker::new(
                    CaptureGrant {
                        owner: SHELL,
                        inputs: &[],
                    },
                    move |picked| result.set(Some(picked)),
                )
                .with_action(),
            );
            ui.inspect_for(SHELL);
        });
        self.settle();
        let (key, revision) = self.stamp();
        let elements = self.runtime.elements();
        let button = elements
            .iter()
            .find(|el| el.key.as_ref() == Some(&key))
            .unwrap();
        let [x, y, w, h] = button.visible;
        let point = (x + w * 0.25, y + h * 0.5);
        self.runtime.pointer_down(point.0, point.1);
        self.runtime.pointer_up(point.0, point.1);
        for _ in 0..5 {
            self.advance();
            if self.runtime.state.inspecting.clicked()
                && !self
                    .runtime
                    .elements()
                    .iter()
                    .any(|el| el.key.as_deref() == Some("inspect-layer") && !el.exiting)
            {
                break;
            }
        }
        assert!(self.runtime.state.inspecting.clicked());
        let draw = self.measure(online, point);
        assert_eq!((&draw.key, &draw.revision), (&key, &revision));
        self.settle();
        let capture = saved.take().expect("picker completed").expect("capture");
        assert_eq!(capture.owner(), SHELL);
        assert_eq!(capture.picked_action(), Some(&target()));
        assert_eq!(capture.revision(), draw.revision);
        assert!(shows(&self.runtime, "Received 0"));
        assert_eq!(
            self.runtime
                .state
                .workspace()
                .query_action(SHELL, READ, &target())
                .unwrap()
                .revision,
            draw.revision
        );
        draw
    }

    // No frame, input or workspace mutation between any of these reads.
    fn measure(&self, online: bool, point: (f32, f32)) -> Draw {
        let window = &self.runtime;
        let (key, revision) = self.stamp();
        let ws = window.state.workspace();
        let explain = |grant| {
            to_json(
                &ws.explain_action(SHELL, READ, &target(), &revision, grant)
                    .unwrap(),
            )
        };
        let private = explain(None);
        assert!(private["declared"].get("availability_input").is_none());
        assert!(
            private["unknown"]
                .as_array()
                .unwrap()
                .contains(&json!("availability_inputs"))
        );
        let report = explain(Some("online"));
        let argument = &report["declared"]["availability_input"];
        assert_eq!(
            argument,
            &json!({"name":"online", "value":online, "revision":revision, "source":"guard_argument"})
        );
        assert_eq!(report["declared"]["action"]["enabled"], online);
        assert_eq!(report["observed"]["disabled"], !online);

        let elements = window.elements();
        // Rune can retain the outgoing pick layer. The point must actually
        // hit the button or its text, even on that first frame.
        let inspector = elements
            .iter()
            .find(|el| el.key.as_deref() == Some("inspect-layer"));
        assert!(inspector.is_none_or(|layer| layer.exiting));
        let mut matched = elements.iter().filter(|el| el.key.as_ref() == Some(&key));
        let button = matched.next().unwrap();
        assert!(matched.next().is_none());
        assert!(!button.exiting && !button.moving && button.opacity > 0.);
        let parent = &elements[button.parent.unwrap()];
        let [x, y, w, h] = button.rect;
        let [left, top, width, height] = parent.rect;
        assert!(x >= left && y >= top && y + h <= top + height);
        let right = left + width;
        assert!(x < right && right < x + w, "{button:?} {parent:?}");
        assert_eq!(button.visible, [x, y, right - x, h]);
        let outside = ((right + x + w) * 0.5, y + h / 2.);
        assert!(window.contains(&key, point.0, point.1));
        assert!(!window.contains(&key, outside.0, outside.1));

        let hit = window
            .element_at_with(point.0, point.1, rune::Pick::default())
            .unwrap();
        assert!(
            hit.path() == button.path
                || hit
                    .path()
                    .strip_prefix(&button.path)
                    .is_some_and(|suffix| suffix.starts_with('/'))
        );
        let paint = paint_clips(window, button.rect, parent.rect);
        let tree = window.accessibility_tree();
        let mut nodes = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.author_id() == Some(&key));
        let (id, node) = nodes.next().expect("matching accessibility author_id");
        assert!(nodes.next().is_none());
        assert_eq!(node.role(), Role::Button);
        assert_eq!(node.label(), Some("Synchronize"));
        assert!(tree.nodes.iter().any(|(other, n)| other != id
            && n.role() == Role::Button
            && n.label() == node.label()));
        assert_eq!(node.is_disabled(), !online);
        assert_eq!(node.supports_action(Action::Click), online);
        let bounds = node.bounds().unwrap();
        let ax = [
            bounds.x0,
            bounds.y0,
            bounds.x1 - bounds.x0,
            bounds.y1 - bounds.y0,
        ];
        for (a, b) in ax.into_iter().zip(button.rect) {
            assert!((a - f64::from(b)).abs() <= 1. / 32.);
        }
        let evidence = json!({
            "frame": self.frame, "commits": window.stats.commits, "key":key,
            "owner":SHELL, "action":target().action, "id":target().id, "revision":revision,
            "argument":argument, "declaration":report["declared"]["action"],
            "ungranted_unknown":private["unknown"], "permitted_unknown":report["unknown"],
            "rect":button.rect, "parent_rect":parent.rect, "ancestor_clipped_rect":button.visible,
            "opacity":button.opacity, "moving":button.moving, "exiting":button.exiting,
            "inside":point, "clipped_out":outside, "paint":paint,
            "inside_hit":hit.path(), "button_path":button.path, "inspector_exiting":inspector.map(|el| el.exiting),
            "contains_inside":window.contains(&key, point.0, point.1), "contains_clipped_out":window.contains(&key, outside.0, outside.1),
            "accesskit":{"author_id":node.author_id(),"role":format!("{:?}", node.role()),
                "bounds":ax,"disabled":node.is_disabled(),"click":node.supports_action(Action::Click)},
        });
        Draw {
            key,
            revision,
            evidence,
        }
    }
}

// At 1x this untransformed row has no overlapping text. Check the actual
// painter scopes: a dimmed button may clip its composited layer instead of
// individual glyphs. Glyph geometry alone would overstate what survived.
fn paint_clips(
    window: &Runtime<Ui>,
    [x, y, w, h]: [f32; 4],
    [l, t, width, height]: [f32; 4],
) -> Value {
    use rune::render::{KIND_LAYER, KIND_LAYER_END};

    let mut layers = Vec::new();
    let mut glyphs = Vec::new();
    let mut inside = 0;
    for instance in &window.instances {
        match instance.params[1] {
            KIND_LAYER => layers.push(instance.clip),
            KIND_LAYER_END => {
                layers.pop().expect("balanced paint layers");
            },
            _ if rune::compose::is_glyph(instance) && instance.fill[3] > 0. => {
                let [a, b, gw, gh] = instance.rect;
                let (cx, cy) = (a + gw / 2., b + gh / 2.);
                if !(x..x + w).contains(&cx) || !(y..y + h).contains(&cy) {
                    continue;
                }
                let mut clip = instance.clip;
                for outer in &layers {
                    clip = [
                        clip[0].max(outer[0]),
                        clip[1].max(outer[1]),
                        clip[2].min(outer[2]),
                        clip[3].min(outer[3]),
                    ];
                }
                assert_eq!(clip, [l, t, l + width, t + height]);
                inside += usize::from(
                    (clip[0]..clip[2]).contains(&cx) && (clip[1]..clip[3]).contains(&cy),
                );
                glyphs.push(json!({"center":[cx,cy],"clip":instance.clip,"outer_clips":layers}));
            },
            _ => {},
        }
    }
    assert!(layers.is_empty());
    assert!(inside > 0);
    json!({"glyphs":glyphs,"centers_inside":inside})
}

#[test]
fn one_draw_joins_guard_clip_and_accessibility() {
    let dir = folder(SOURCE);
    let ui = Ui::open(dir.path().to_owned(), None);
    let mut window = Window {
        runtime: Runtime::new(ui, view, (480., 240.), Env::new(true, 1.)),
        frame: 0,
    };
    window.runtime.poll = Some(poll);
    window.settle();
    assert!(
        window.runtime.state.workspace().problems().is_empty(),
        "{:?}",
        window.runtime.state.workspace().problems()
    );
    let blocked = window.inspect(false);
    let blocked_click = window
        .runtime
        .accessibility_action(&blocked.key, Action::Click, None);
    assert!(!blocked_click);
    window.settle();
    assert!(shows(&window.runtime, "Received 0"));

    // Change Luau first. Rune has not committed a new element tree yet.
    let frame = window.frame;
    window
        .runtime
        .update(|ui, _| ui.workspace_mut().send(SHELL, SHELL, Data::from("connect")));
    let stale = {
        let ws = window.runtime.state.workspace();
        let error = ws
            .explain_action(SHELL, READ, &target(), &blocked.revision, Some("online"))
            .unwrap_err();
        assert_eq!(error, ActionError::Stale);
        let current = ws.query_action(SHELL, READ, &target()).unwrap();
        assert!(!current.item.disabled);
        let tree = window.runtime.accessibility_tree();
        let (_, old) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some(&blocked.key))
            .unwrap();
        assert!(old.is_disabled());
        json!({"frame":frame, "recorded":blocked.revision, "current":current.revision, "accesskit_disabled":old.is_disabled(), "result":error.code()})
    };
    window.settle();
    let ready = window.inspect(true);
    assert_eq!(ready.key, blocked.key);
    assert_ne!(ready.revision, blocked.revision);
    let ready_click = window
        .runtime
        .accessibility_action(&ready.key, Action::Click, None);
    assert!(ready_click);
    window.settle();
    assert!(shows(&window.runtime, "Received 1"));
    let evidence = json!({
        "renderer":"Rune", "scale":1, "viewport":[480,240],
        "blocked":blocked.evidence, "before_renderer_commit":stale, "ready":ready.evidence,
        "after_inspection": {"blocked_click":blocked_click, "ready_click":ready_click,
            "one_received": shows(&window.runtime,"Received 1")}
    });
    println!("GUARD_VISIBILITY {evidence}");
}
