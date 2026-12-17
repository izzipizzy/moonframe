//! The UI lends the worker a captured draw. The worker replays both
//! programs in isolation. Only a fresh decision can obtain a write.
use {
    crate::edit::Spec,
    moonframe_core::{
        CaptureError, CaptureGrant, Data, FontSize, Node, Paint, SHELL, SemanticAction, Workspace,
    },
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{WindowAgent, proposal::module::LocalReview},
    },
    serde_json::{Value, json},
    std::{
        fs,
        path::PathBuf,
        sync::{
            Arc,
            mpsc::{self, Receiver, SyncSender},
        },
        time::Duration,
    },
};

type Wake = Arc<dyn Fn() + Send + Sync>;
type Callback = Box<dyn FnOnce(&Workspace, &mut Option<LocalReview>) + Send>;
const TIMEOUT: Duration = Duration::from_secs(5);
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: SHELL,
    inputs: &["studio"],
};

pub struct Reviewer {
    root: PathBuf,
    bind: Receiver<Wake>,
    wake: Option<Wake>,
    queue: SyncSender<Callback>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pick {
    pub component: &'static str,
    pub app: &'static str,
    pub id: String,
    pub width: u32,
}

impl Pick {
    fn check(&self, ws: &Workspace, spec: Spec, approving: bool) -> Result<Option<i64>, String> {
        let state = ws
            .shell()
            .state()
            .and_then(Result::ok)
            .ok_or("No inspected row")?;
        if state.get("app").and_then(|v| v.as_str()) != Some(self.app)
            || state.get("id").and_then(|v| v.as_str()) != Some(&self.id)
            || state.get("width").and_then(|v| v.as_i64()) != Some(self.width.into())
        {
            return Err("Target or width changed. Inspect again.".into());
        }
        // Returning to the same row cannot revive a discarded ticket.
        // Only an active, unexpired approval from this shell may write.
        if approving
            && !state.get("pending").is_some_and(|pending| {
                pending.get("op").and_then(Data::as_str) == Some("approve")
                    && pending.get("stale").is_none()
            })
        {
            return Err("Review expired. Preview again.".into());
        }
        let row = ws
            .explain_row(SHELL, &self.target(), false)
            .map_err(|_| "The inspected row is no longer visible. Inspect again.")?;
        let decision = row.get("declared").and_then(|v| v.get("layout"));
        let spec = spec.json();
        let feature = match spec["layout"].as_str() {
            Some("hide") => "detail",
            Some("adaptive") => "inline_detail",
            _ if decision.is_none() => return Ok(None),
            _ => return Err("The displayed rule changed. Pick again.".into()),
        };
        let actual = decision.ok_or("The row has no current public width decision.")?;
        let minimum = actual.get("minimum").and_then(Data::as_i64);
        if actual.get("feature").and_then(Data::as_str) != Some(feature)
            || actual.get("width").and_then(Data::as_i64) != Some(self.width.into())
            || minimum != spec["minimum"].as_i64()
            || actual.get("shown").and_then(Data::as_bool)
                != minimum.map(|n| i64::from(self.width) >= n)
        {
            return Err("The displayed width rule changed. Pick again.".into());
        }
        Ok(actual.get("line").and_then(Data::as_i64))
    }

    fn target(&self) -> SemanticAction {
        SemanticAction {
            action: "studio.select".into(),
            id: self.id.clone(),
        }
    }
}

// The demo presents both lists as stacks. Verify that a presentation edit
// preserves each row's identity, selection and actual click in order.
fn rows<'a>(node: &'a Node, out: &mut Vec<(&'a SemanticAction, bool, &'a moonframe_core::Action)>) {
    if let Node::Stack(stack) = node {
        if let Some(target) = node.semantic_action()
            && target.action == "studio.select"
            && let Some(action) = &stack.action
        {
            out.push((target, stack.selected, action));
        }
        for child in &stack.children {
            rows(child, out);
        }
    }
}

// Only the generated label pair can cross into the trusted synthetic
// playground. Never serialize a Node, its handlers, or surrounding inputs.
fn sample(view: &Node) -> Option<Value> {
    let Node::Stack(anchor) = view else {
        return None;
    };
    let [Node::Stack(label)] = anchor.children.as_slice() else {
        return None;
    };
    if !(1..=2).contains(&label.children.len()) {
        return None;
    }
    let mut children = Vec::new();
    for child in &label.children {
        let Node::Text(text) = child else {
            return None;
        };
        let color = text.look.style.color?;
        let Paint::Fixed(shade) = color.paint else {
            return None;
        };
        if shade.light != shade.dark || color.alpha != 1.0 || text.text.len() > 256 {
            return None;
        }
        let size = match text.size {
            Some(FontSize::Step(step)) => Some(step.name()),
            Some(FontSize::Pixels(_)) => return None,
            None => None,
        };
        children.push(json!({
            "text": text.text, "truncate": text.truncate, "size": size,
            "weight": text.weight.map(|w| w.name()), "tone": text.tone.map(|t| t.name()),
            "color": format!("#{:08x}", shade.light),
        }));
    }
    Some(json!({
        "direction": label.direction.name(), "align": label.align.name(),
        "grow": label.frame.grow, "gap": label.look.style.gap, "children": children,
    }))
}

pub fn connect(root: PathBuf) -> (WindowAgent, Reviewer) {
    let (install, bind) = mpsc::sync_channel(1);
    let (queue, jobs) = mpsc::sync_channel::<Callback>(1);
    let mut pending = None;
    let agent = WindowAgent::local_host(
        move |wake| {
            let _ = install.try_send(wake);
        },
        move |ws| {
            if let Ok(job) = jobs.try_recv() {
                job(ws, &mut pending);
            }
        },
    );
    (agent, Reviewer {
        root,
        bind,
        wake: None,
        queue,
    })
}

impl Reviewer {
    fn call<T: Send + 'static>(
        &mut self,
        run: impl FnOnce(&Workspace, &mut Option<LocalReview>) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        if self.wake.is_none() {
            self.wake = Some(
                self.bind
                    .recv_timeout(TIMEOUT)
                    .map_err(|_| "No window connected")?,
            );
        }
        let wake = self.wake.as_ref().ok_or("Window closed")?;
        let (send, recv) = mpsc::sync_channel(1);
        self.queue
            .try_send(Box::new(move |ws, pending| {
                let _ = send.try_send(run(ws, pending));
            }))
            .map_err(|_| "Window is busy")?;
        wake();
        recv.recv_timeout(TIMEOUT)
            .map_err(|_| "Window did not answer")?
    }

    pub fn verify(&mut self, pick: Pick, spec: Spec) -> Result<Option<i64>, String> {
        self.call(move |ws, _| pick.check(ws, spec, false))
    }

    /// Preview publication changes the shell, so approval checks the same
    /// immutable program again on a fresh capture of the current inputs.
    pub fn review(
        &mut self,
        pick: &Pick,
        spec: Spec,
        after: String,
        approval: Option<Value>,
    ) -> Result<Value, String> {
        let before = spec.source();
        let source = self
            .root
            .join(format!("components/{}.luau", pick.component));
        let current =
            fs::read_to_string(&source).map_err(|_| "Cannot read the original component")?;
        if current != before {
            return Err("Source changed. This review has expired.".into());
        }
        let target = pick.clone();
        let approving = approval.is_some();
        let job = self.call(move |ws, pending| {
            target.check(ws, spec, approving)?;
            let revision = ws
                .component_revision(SHELL, GRANT)
                .map_err(|e| format!("Cannot read the live row ({e:?})"))?;
            let draw = ws
                .capture_component(SHELL, &revision, GRANT)
                .map_err(|e| format!("Cannot capture the live row ({e:?})"))?;
            let (review, job) =
                LocalReview::prepare(ws, target.component, before, after, vec![(draw, GRANT)])
                    .map_err(|e| format!("Cannot stage the component ({e:?})"))?;
            *pending = Some(review);
            Ok(job)
        })?;
        // Both full programs come from the closed Spec compiler. Unchanged
        // draws are valid, e.g. moving a breakpoint outside the current pane.
        let target = pick.target();
        let checked = job
            .inert_subtree("studio-label")
            .run_inert(|_, old, new| {
                let (mut before, mut after) = (Vec::new(), Vec::new());
                rows(&old, &mut before);
                rows(new, &mut after);
                if before != after || !after.iter().any(|(key, ..)| **key == target) {
                    return Err(CaptureError::Unsupported);
                }
                Ok(())
            })
            .map_err(|e| format!("Preview failed ({e:?})"))?;
        let (sample, patch) = self.call(move |ws, pending| {
            let preview = pending
                .take()
                .ok_or("Preview expired")?
                .finish(ws, checked)
                .map_err(|_| "View changed. Try again.")?;
            let label = preview
                .inert_view(0)
                .and_then(sample)
                .ok_or("Unsupported sample")?;
            if let Some(expected) = approval {
                if expected != label {
                    return Err("Sample changed. Preview again.".into());
                }
                let patch = preview
                    .approve(ws, &current)
                    .map_err(|_| "Approval expired")?;
                return Ok((label, Some(patch)));
            }
            Ok((label, None))
        })?;
        if let Some(patch) = patch {
            let owner = format!("component:{}", pick.component);
            let receipt = commit_reviewed(self.root.clone(), &owner, patch, || {})
                .map_err(|_| "Could not start the save")?;
            receipt
                .recv()
                .map_err(|_| "Save interrupted")?
                .map_err(|e| format!("Save failed ({e})"))?;
        }
        Ok(sample)
    }
}
