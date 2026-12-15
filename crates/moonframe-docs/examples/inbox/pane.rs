//! A logical viewport for the shared workspace. Keep scroll position and
//! the keyboard cursor independent of the highlighted conversation.
use {
    crate::{
        Result,
        feed::{COUNT, accept},
        stages::Stages,
    },
    moonframe_core::{Acting, Data, ListAnchor, ListWindow, SemanticAction, ViewAct, Workspace},
    moonframe_providers::{Newest, to_json},
    serde_json::{Value, json},
    std::time::{Duration, Instant},
};

const LIST: &str = "threads";
const HEIGHT: f32 = 384.0;

pub(crate) struct Pane {
    owner: &'static str,
    first: usize,
    inset: f32,
    scroll: f32,
    anchor: ListAnchor,
    worker: std::thread::ThreadId,
    pub(crate) selected: String,
    pub(crate) focus: String,
}

fn reference(owner: &str, id: &str) -> String {
    SemanticAction {
        action: "inbox.open".into(),
        id: id.into(),
    }
    .reference(owner)
}

impl Pane {
    pub(crate) fn start(
        ws: &mut Workspace,
        owner: &'static str,
        wake: Newest,
        first: usize,
        inset: f32,
    ) -> Result<Self> {
        ws.trace_view(owner, true);
        let (data, stamp) = accept(wake, 1)?;
        ws.set_host_input(owner, data, Some(stamp));
        ws.set_list_window(owner, LIST, ListWindow {
            start: first,
            ..ListWindow::FIRST
        });
        let list = ws.list(owner, LIST).ok_or("no inbox list")?;
        let anchor = list
            .row_anchor(first)
            .ok_or("missing or ambiguous conversation anchor")?;
        let pane = Self {
            owner,
            worker: stamp.worker.ok_or("missing live worker")?,
            first,
            inset,
            scroll: list.row_height.top(first) + inset,
            anchor,
            selected: format!("thread/{}", first + 4),
            focus: format!("thread/{}", first + 2),
        };
        pane.click(ws, &pane.selected)?;
        ws.send(
            owner,
            owner,
            Data::map([("focus", Data::String(pane.focus.clone()))]),
        );
        Ok(pane)
    }

    pub(crate) fn activate_focus(&self, ws: &mut Workspace) -> Result<()> {
        let state = ws
            .slot(self.owner)
            .and_then(|slot| slot.state())
            .ok_or("missing cursor state")??;
        let id = state
            .get("focus")
            .and_then(Data::as_str)
            .ok_or("lost cursor")?;
        self.click(ws, id)
    }

    fn click(&self, ws: &mut Workspace, id: &str) -> Result<()> {
        let Acting::Send { owner, action } = ws.view_act(
            self.owner,
            &|name| name == self.owner,
            &reference(self.owner, id),
            &ViewAct::Click,
        )?
        else {
            return Err("missing conversation click".into());
        };
        if owner != self.owner || ws.dispatch(&owner, &action).is_some() {
            return Err("misdirected click".into());
        }
        Ok(())
    }

    pub(crate) fn apply(
        &mut self,
        ws: &mut Workspace,
        wake: Newest,
        request: u64,
        stages: &mut Stages,
    ) -> Result<Duration> {
        let before = if stages.enabled() {
            let count = ws
                .slot(self.owner)
                .ok_or("missing inbox")?
                .view_history()
                .count();
            stages.at(self.owner, "pre_drain_ns", Instant::now())?;
            count
        } else {
            0
        };
        let (data, stamp) = accept(wake, request)?;
        let start = Instant::now();
        let drawn = ws.set_host_input(self.owner, data, Some(stamp));
        let installed = stages.enabled().then(Instant::now);
        // A small prepend leaves the old top row within the rebuilt window.
        // Never search the entire topic or silently substitute an index.
        let list = ws.list(self.owner, LIST).ok_or("missing replacement")?;
        let first = list
            .anchor_index(&self.anchor)
            .ok_or("missing or ambiguous conversation anchor")?;
        self.scroll = list.row_height.top(first) + self.inset;
        ws.set_list_window(self.owner, LIST, ListWindow {
            start: first,
            ..ListWindow::FIRST
        });
        let end = Instant::now();
        let apply = end.duration_since(start);
        if let Some(installed) = installed {
            stages.at(self.owner, "drain_ns", start)?;
            stages.at(self.owner, "install_ns", installed)?;
            stages.at(self.owner, "restore_ns", end)?;
            stages.winner(ws, self.owner, stamp, before, drawn, apply)?;
        }
        Ok(apply)
    }

    pub(crate) fn observe(&self, ws: &Workspace, inserted: usize, request: u64) -> Result<Value> {
        let owner = self.owner;
        if let Some((name, error)) = ws.problems().first() {
            return Err(format!("{name}: {error}").into());
        }
        let tree = ws.view_tree(owner, &|name| name == owner, &|_, _| None)?;
        let meta = tree
            .nodes
            .iter()
            .find_map(|n| n.list.as_deref())
            .ok_or("missing list metadata")?;
        let slot = ws.slot(owner).ok_or("missing inbox")?;
        let state = slot.state().ok_or("no state")??;
        let list = ws.list(owner, LIST).ok_or("list disappeared")?;
        let shown = list.row_height.shown(self.scroll, HEIGHT, list.count);
        let inset = self.scroll - list.row_height.top(shown.start);
        let expected = self.first + inserted;
        let window = ListWindow {
            start: expected,
            ..ListWindow::FIRST
        };
        if tree.truncated
            || meta.count != COUNT + inserted
            || meta.requested != window
            || meta.built != window
            || shown != (expected..expected + 7)
            || (inset - self.inset).abs() > f32::EPSILON
        {
            return Err(format!("{owner} displaced viewport {shown:?}, {meta:?}").into());
        }
        let rows = tree
            .nodes
            .iter()
            .filter(|n| n.semantic.is_some())
            .collect::<Vec<_>>();
        let selected = rows
            .iter()
            .filter(|n| n.selected)
            .map(|n| &n.reference)
            .collect::<Vec<_>>();
        let visible = rows
            .get(..shown.len())
            .ok_or("short visible range")?
            .iter()
            .map(|n| n.reference.as_str())
            .collect::<Vec<_>>();
        let expected_refs = (self.first..self.first + shown.len())
            .map(|i| reference(owner, &format!("thread/{i}")))
            .collect::<Vec<_>>();
        if visible != expected_refs
            || selected != [&reference(owner, &self.selected)]
            || state.get("selected").and_then(Data::as_str) != Some(self.selected.as_str())
            || state.get("focus").and_then(Data::as_str) != Some(self.focus.as_str())
        {
            return Err(format!("{owner} lost selection, cursor or visible identities").into());
        }
        let stamp = ws.host_revision(owner).ok_or("missing installed stamp")?;
        let source = slot.drawn_input(owner).ok_or("missing built input")?;
        if source.worker != Some(self.worker) || source.revision != stamp {
            return Err(format!("{owner} built from the wrong worker or revision").into());
        }
        let draws = slot
            .view_history()
            .filter_map(|s| s.source_revision.map(|r| r.request))
            .collect::<Vec<_>>();
        let expected_draws = if request == 1 {
            vec![1]
        } else {
            vec![1, request]
        };
        if stamp.request != request
            || stamp.generation != request
            || draws != expected_draws
            || slot.view_history().any(|s| !s.succeeded)
        {
            return Err(format!("{owner} unexpected draws {draws:?}").into());
        }
        let ListAnchor::Semantic(anchor) = &self.anchor else {
            return Err("expected a semantic conversation anchor".into());
        };
        Ok(json!({
            "list":to_json(&meta.data()), "shown":[shown.start,shown.end], "visible":visible,
            "anchor":anchor.id,"inset":inset,"scroll":self.scroll,"height":HEIGHT,
            "selected":selected, "focus":state.get("focus").and_then(Data::as_str),
            "request":stamp.request,"generation":stamp.generation,"draws":draws,
            "work":slot.view_history().count()
        }))
    }
}
