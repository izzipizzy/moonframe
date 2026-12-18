//! Inspect Element, for a mod that asks (`command = "inspect"`): the next
//! click picks what lies under it, and the mod hears on `app/inspect` what
//! was picked. While picking, a layer over the window takes the pointer; it
//! goes before the pick, so the pick finds what is under it.

use {
    crate::Ui,
    moonframe_core::{DEMO, Data},
    rune::{Picked, Tx},
    std::collections::BTreeMap,
};

pub(crate) const STACK_LABEL: &str = "moonframe.stack-label";

/// What a node records of itself while picking, by its element's key.
#[derive(Clone)]
pub(crate) struct Crumb {
    pub(crate) element: String,
    pub(crate) owner: String,
    pub(crate) line: Option<u32>,
    pub(crate) layout: Option<std::rc::Rc<moonframe_core::LayoutHit>>,
    pub(crate) boundary: bool,
    pub(crate) picked_action: Option<std::rc::Rc<(String, moonframe_core::SemanticAction)>>,
}

/// The pick under way.
#[derive(Default)]
pub(crate) struct Inspecting {
    /// A host geometry read needs keys but no pointer layer or mod reply.
    pub(crate) layout_tracking: bool,
    /// The mod that started it, while the layer is up.
    pub(crate) asker: Option<String>,
    /// One-shot layout inspection must never enter the report/capture path.
    layout_only: bool,
    /// A layout pick must survive removal of the input layer unchanged.
    released: Option<std::rc::Rc<(String, moonframe_core::SemanticAction)>>,
    /// Where the click landed, and the frames left until the layer is gone.
    click: Option<((f32, f32), u8)>,
    /// Monotonic generation so cancelled or superseded picks never hijack a new one.
    generation: u64,
}

impl Inspecting {
    /// Whether the click has come, so the layer is to go.
    pub(crate) fn clicked(&self) -> bool {
        self.click.is_some()
    }
}

impl Ui {
    /// Record host-only geometry keys on the next draw without arming a
    /// mod inspector, intercepting input or sending a report.
    pub fn track_layout(&mut self, enabled: bool) {
        self.inspecting.layout_tracking = enabled;
        self.crumbs.borrow_mut().clear();
    }

    /// Bind the actual topmost point hit through its rendered ancestors.
    /// A missing key, clipped row or independent control ends the search.
    pub fn layout_at<R>(
        runtime: &rune::Runtime<Self>,
        x: f32,
        y: f32,
        visit: impl FnOnce(&moonframe_core::LayoutHit) -> R,
    ) -> Option<R> {
        let ui = &runtime.state;
        if !ui.inspecting.layout_tracking
            || ui.inspecting.asker.is_some()
            || !ui.is_main()
            || !x.is_finite()
            || !y.is_finite()
        {
            return None;
        }
        let picked = runtime.element_at(x, y)?;
        let elements = runtime.elements();
        let mut hits = elements.iter().filter(|el| el.path == picked.path());
        let mut el = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        let crumbs = ui.crumbs.borrow();
        let mut owner = None;
        loop {
            let [left, top, w, h] = el.visible;
            if el.exiting
                || el.opacity <= 0.
                || el.rect != el.visible
                || !(x >= left && x < left + w && y >= top && y < top + h)
            {
                return None;
            }
            // Only a direct, passive text child of a stack can cross
            // this unkeyed edge. Mounts and independent controls cannot.
            if el.key.is_none() && el.trace_name == Some(STACK_LABEL) && el.path == picked.path() {
                el = elements.get(el.parent?)?;
                continue;
            }
            let crumb = crumbs.get(el.key.as_deref()?)?;
            if *owner.get_or_insert(&crumb.owner) != &crumb.owner {
                return None;
            }
            if crumb.layout.is_some() || crumb.boundary {
                let hit = crumb.layout.clone()?;
                drop(crumbs);
                return Some(visit(&hit));
            }
            el = elements.get(el.parent?)?;
        }
    }

    /// Starts picking for the mod `from`, as `inspect_for` does on GPUI.
    pub(crate) fn inspect_for(&mut self, from: &str) {
        self.begin_inspect(from, false);
    }

    pub(crate) fn inspect_layout_for(&mut self, from: &str) {
        self.begin_inspect(from, true);
    }

    fn begin_inspect(&mut self, from: &str, layout_only: bool) {
        // A preview starts nothing.
        if from.starts_with(DEMO) {
            return;
        }
        if self.inspecting.asker.is_some() {
            self.answer_pick(None);
        }
        self.inspecting.generation = self.inspecting.generation.wrapping_add(1);
        self.inspecting.click = None;
        self.inspecting.layout_only = layout_only;
        self.inspecting.asker = Some(from.to_owned());
        let started = BTreeMap::from([
            ("asker".to_owned(), Data::String(from.to_owned())),
            ("picking".to_owned(), Data::Bool(true)),
        ]);
        self.workspace_mut()
            .app_topic("inspect", from, Data::Map(started));
    }

    /// The click that ends the pick, at `(x, y)` in the window.
    pub(crate) fn pick_at(&mut self, at: (f32, f32), tx: &mut Tx) {
        if self.inspecting.asker.is_none() {
            return;
        }
        if self.inspecting.layout_only {
            // Read the presented tree under the input layer *before* it
            // goes away. The unscoped pick below checks occlusion again.
            let generation = self.inspecting.generation;
            let owner = self.shows.as_deref().unwrap_or(moonframe_core::SHELL);
            let root = format!("{}>{owner}", moonframe_core::SHELL);
            tx.element_at_in(root, at.0, at.1, move |ui: &mut Ui, hit, _| {
                if ui.inspecting.generation == generation {
                    ui.inspecting.released = hit
                        .as_ref()
                        .and_then(|picked| ui.crumb_of(picked))
                        .and_then(|crumb| crumb.picked_action);
                }
            });
        }
        self.inspecting.click = Some((at, 2));
        if let Some(wake) = &self.waker {
            wake();
        }
    }

    /// Each frame: asks what is under the click, once the layer has gone.
    pub(crate) fn settle_pick(&mut self, tx: &mut Tx) {
        if self.inspecting.asker.is_none() {
            self.inspecting.click = None;
            return;
        }
        match self.inspecting.click {
            Some(((x, y), 0)) => {
                self.inspecting.click = None;
                let generation = self.inspecting.generation;
                let any = rune::Pick::new().transparent(!self.inspecting.layout_only);
                tx.element_at_with(
                    x,
                    y,
                    any,
                    move |ui: &mut Ui, picked: Option<Picked>, _: &mut Tx| {
                        if ui.inspecting.generation == generation {
                            ui.answer_pick(picked.as_ref());
                        }
                    },
                );
            },
            Some((at, frames)) => {
                self.inspecting.click = Some((at, frames - 1));
                if let Some(wake) = &self.waker {
                    wake();
                }
            },
            None => {},
        }
    }

    /// Tells the mod that asked what was picked, if anything: `{ asker,
    /// picking = false, picked, element?, mod?, at?, report? }`.
    pub(crate) fn answer_pick(&mut self, picked: Option<&Picked>) {
        self.inspecting.click = None;
        self.inspecting.generation = self.inspecting.generation.wrapping_add(1);
        let Some(asker) = self.inspecting.asker.take() else {
            return;
        };
        let crumb = picked.and_then(|picked| self.crumb_of(picked));
        if std::mem::take(&mut self.inspecting.layout_only) {
            let released = self.inspecting.released.take();
            let hit = crumb.as_ref().and_then(|node| {
                let action = node.picked_action.as_deref()?;
                (Some(action) == released.as_deref()).then_some((node.owner.as_str(), action))
            });
            self.workspace_mut().finish_layout_pick(&asker, hit);
            return;
        }
        // Mod windows share the workspace, but never the main window's grant.
        if self.is_main() {
            self.workspace_mut().finish_capture_pick_with_action(|_| {
                let node = crumb.as_ref()?;
                Some((node.owner.clone(), node.picked_action.as_deref().cloned()))
            });
        }
        let mut fields = BTreeMap::from([
            ("asker".to_owned(), Data::String(asker.clone())),
            ("picking".to_owned(), Data::Bool(false)),
            ("picked".to_owned(), Data::Bool(crumb.is_some())),
        ]);
        if let Some(crumb) = crumb {
            let source = self
                .workspace()
                .slot(&crumb.owner)
                .and_then(|slot| slot.source())
                .map(ToOwned::to_owned);
            let file = source
                .as_ref()
                .map_or_else(|| crumb.owner.clone(), |path| path.display().to_string());
            let at = match crumb.line {
                Some(line) => format!("{file}:{line}"),
                None => file,
            };
            // Where to copy the file when it ships signed, as on GPUI.
            let copy_to = moonframe_providers::installed().and_then(|installed| {
                Some(
                    installed
                        .folder
                        .join(moonframe_packages::paths::overlay(source.as_deref()?)?),
                )
            });
            let report = self.workspace().pick_report_with_action(
                &moonframe_core::PickReport {
                    element: &crumb.element,
                    owner: &crumb.owner,
                    at: &at,
                    copy_to: copy_to.as_deref(),
                    ..moonframe_core::PickReport::default()
                },
                Some(&asker),
                crumb.picked_action.as_deref(),
            );
            if asker == moonframe_core::DEVTOOLS {
                self.select_source(&crumb, &at, &report);
            }
            fields.insert("element".to_owned(), Data::String(crumb.element));
            fields.insert("mod".to_owned(), Data::String(crumb.owner));
            fields.insert("at".to_owned(), Data::String(at));
            fields.insert("report".to_owned(), Data::String(report));
        }
        self.workspace_mut()
            .app_topic("inspect", &asker, Data::Map(fields));
    }

    /// The node `picked` drew, or the nearest around it that keeps a crumb.
    fn crumb_of(&self, picked: &Picked) -> Option<Crumb> {
        let crumbs = self.crumbs.borrow();
        if let Some(found) = picked.key().and_then(|key| crumbs.get(key)) {
            return Some(found.clone());
        }
        let mut path = picked.path();
        loop {
            if let Some(found) = crumbs.get(path) {
                return Some(found.clone());
            }
            path = &path[..path.rfind('/')?];
        }
    }
}
