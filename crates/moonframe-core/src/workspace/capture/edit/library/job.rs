//! Freeze only approved draws. Both isolated VMs start and die on the worker.
use {
    crate::{
        CaptureError, CaptureGrant, ComponentCapture, Data, ListWindow, Node, Stylesheet,
        Workspace,
        component::{Library, LibrarySnapshot},
        module::{AppData, Interface, Module, Program, Reads},
        workspace::capture::{
            collect::{MAX_BYTES, check_view_budget},
            edit::same_data,
            replay::Inputs,
        },
    },
    std::{collections::BTreeMap, rc::Rc},
};

/// Single-use private job. The host retains the original captures and must
/// recheck them with Workspace::checked_component_path at approval.
pub struct ComponentReplay {
    name: String,
    after: String,
    library: LibrarySnapshot,
    draws: Vec<Draw>,
}

struct Draw {
    owner: String,
    source: Code,
    library: LibrarySnapshot,
    sheet: Stylesheet,
    state: Data,
    props: Data,
    app: AppData,
    lists: BTreeMap<String, ListWindow>,
    strict: bool,
    reads: Reads,
    expected: Node,
    interface: Interface,
}

enum Code {
    // keep-sorted start
    Component(String),
    Mod(String),
    // keep-sorted end
}

impl Code {
    fn program(&self) -> Program<'_> {
        match self {
            Self::Component(name) => Program::Component(name),
            Self::Mod(source) => Program::Mod(source),
        }
    }
}

impl Workspace {
    /// Snapshot a host-trusted component change without running any code.
    /// Each owner contributes its captured app lens, never the workspace's
    /// entire app data. The loaded libraries also preserve dynamic imports.
    pub fn prepare_component_change(
        &self,
        name: &str,
        before: &str,
        after: &str,
        draws: &[(&ComponentCapture, CaptureGrant<'_>)],
    ) -> Result<ComponentReplay, CaptureError> {
        self.checked_component_path(name, before, draws)?;
        if after.len() > MAX_BYTES {
            return Err(CaptureError::Limit);
        }
        if after.is_empty() || before == after {
            return Err(CaptureError::Unsupported);
        }
        let mut frozen = Vec::with_capacity(draws.len());
        for (draw, _) in draws {
            let source = match (draw.source.as_deref(), draw.component.as_deref()) {
                (Some(source), None) => Code::Mod(source.into()),
                (None, Some(name)) => Code::Component(name.into()),
                _ => return Err(CaptureError::Unsupported),
            };
            let live = self
                .slot(draw.owner())
                .and_then(|s| s.module.as_ref())
                .ok_or(CaptureError::Missing)?;
            frozen.push(Draw {
                owner: draw.owner.clone(),
                source,
                library: draw.library.snapshot(),
                sheet: (*draw.sheet).clone(),
                state: draw.state.clone(),
                props: draw.props.clone(),
                app: (*draw.app).clone(),
                lists: draw.lists.clone(),
                strict: draw.strict,
                reads: draw.reads.clone(),
                expected: draw.expected.clone(),
                interface: live.interface(),
            });
        }
        Ok(ComponentReplay {
            name: name.into(),
            after: after.into(),
            library: self.library.snapshot(),
            draws: frozen,
        })
    }
}

impl ComponentReplay {
    /// Verified original and candidate trees in capture order. The trees
    /// are private evidence, never permission to publish.
    pub fn run(self) -> Result<Vec<(Node, Node)>, CaptureError> {
        let library = Library::from_snapshot(self.library)
            .replacing(&self.name, &self.after)
            .ok_or(CaptureError::Missing)?;
        self.draws
            .into_iter()
            .map(|draw| draw.run(&library))
            .collect()
    }
}

impl Draw {
    fn run(self, library: &Library) -> Result<(Node, Node), CaptureError> {
        let app = Rc::new(self.app);
        let (original, reads) = Inputs {
            owner: &self.owner,
            state: &self.state,
            props: &self.props,
            app: &app,
            lists: &self.lists,
            strict: self.strict,
        }
        .render(
            self.source.program(),
            &Library::from_snapshot(self.library),
            &self.sheet,
        )?;
        if reads != self.reads || original != self.expected {
            return Err(CaptureError::Replay);
        }
        let mut candidate = Module::replay(
            &self.owner,
            self.source.program(),
            &self.state,
            &self.props,
            library,
        )
        .map_err(|_| CaptureError::Replay)?;
        if candidate.interface() != self.interface {
            return Err(CaptureError::Unsupported);
        }
        candidate
            .rules(&self.sheet)
            .map_err(|_| CaptureError::Replay)?;
        let (view, problems, reads) = candidate
            .render_view(&app, &self.sheet, &self.lists, self.strict, None)
            .map_err(|_| CaptureError::Replay)?;
        if !problems.is_empty() {
            return Err(CaptureError::Replay);
        }
        if reads != self.reads || !same_data(&candidate, &self.state, &self.props)? {
            return Err(CaptureError::Unsupported);
        }
        check_view_budget(&view)?;
        Ok((original, view))
    }
}
