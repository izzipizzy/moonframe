//! Same on-demand probe for the two headless Files resize tests.
use moonframe_core::{ActionPermission, ActionScope, Data, SemanticAction, Workspace};

pub(crate) const SOURCE: &str = include_str!("../../../../app/mods/explorer/main.luau");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    Measured,
    Exact,
    Band,
}

impl Width {
    pub(crate) fn shell(self) -> Option<&'static str> {
        match self {
            Self::Measured => None,
            Self::Exact => Some(include_str!("files_width.luau")),
            Self::Band => Some(include_str!("files_band.luau")),
        }
    }

    pub(crate) fn steps(self) -> &'static [i64] {
        match self {
            Self::Band => &[240, 241, 239, 238, 239, 240, 239, 241],
            _ => &[239, 240, 241, 239, 241],
        }
    }
}

pub(crate) struct Observation {
    revision: String,
    predicate: String,
    sizes: bool,
}

impl Observation {
    pub(crate) fn read(ws: &Workspace, owner: &str, sizes: bool) -> Self {
        let target = SemanticAction {
            action: "explorer.select".into(),
            id: "/sample/src/main.rs".into(),
        };
        let scope = ActionScope {
            permission: ActionPermission::Read,
            namespace: None,
        };
        let snapshot = ws.query_action(owner, scope, &target).unwrap();
        assert!(snapshot.item.selected);
        let why = ws.explain_row(owner, &target, false).unwrap();
        assert_eq!(
            why.get("observed").unwrap().get("selected"),
            Some(&Data::Bool(true))
        );
        let selection = why.get("declared").unwrap().get("selection").unwrap();
        assert_eq!(selection.get("selected"), Some(&Data::Bool(true)));
        let predicate = selection.get("predicate").unwrap().as_str().unwrap();
        Self {
            revision: snapshot.revision,
            predicate: predicate.to_owned(),
            sizes,
        }
    }

    pub(crate) fn record(&self, host: &str, phase: &str, requested: i64, allocated: f32) {
        let Self {
            revision,
            predicate,
            sizes,
        } = self;
        eprintln!(
            "files-frame,{host},{phase},{requested},{allocated},{revision},{predicate},{sizes}"
        );
    }

    pub(crate) fn check_enter(&self, cursor: &Self) {
        assert_eq!(cursor.predicate, "keyboard_cursor");
        assert_eq!(self.predicate, "selected_item");
        assert_ne!(self.revision, cursor.revision);
    }

    pub(crate) fn check_first(&self, width: i64) {
        assert_eq!(self.sizes, width >= 240);
        assert_eq!(self.predicate, "selected_item");
    }

    /// The shell changes on every step. Only crossing the boundary
    /// should run Files, and that run has to land in the first draw.
    pub(crate) fn check_band(
        &self,
        host: &str,
        width: i64,
        previous: &Self,
        first: &Self,
        first_views: usize,
        settled_views: usize,
    ) {
        let crossed = previous.sizes != self.sizes;
        eprintln!(
            "width-band,{host},{width},{crossed},{first_views},{settled_views},{},{}",
            previous.revision, self.revision
        );
        assert_eq!(first_views, 1 + usize::from(crossed));
        assert_eq!(settled_views, first_views);
        assert_eq!(first.revision, self.revision);
        assert_eq!(previous.revision != self.revision, crossed);
    }

    pub(crate) fn check_settled(&self, first: &Self, width: i64) {
        assert_eq!(self.sizes, width >= 240);
        assert_eq!(self.predicate, "selected_item");
        assert_eq!(self.predicate, first.predicate);
        if self.sizes != first.sizes {
            assert_ne!(self.revision, first.revision);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Study {
    First,
    Band,
}

impl Study {
    pub(crate) fn variants(self, mut run: impl FnMut(&str, &str, Width)) {
        let read = |name| std::env::var_os(name).map(|path| std::fs::read_to_string(path).unwrap());
        let before = read("MOONFRAME_EXPLORER_BASE");
        match self {
            Self::First => {
                if let Some(old) = before {
                    run("before", &old, Width::Measured);
                }
                // Allow replay of the archived source pair after later changes.
                let archived = read("MOONFRAME_EXPLORER_SOURCE");
                let source = archived.as_deref().unwrap_or(SOURCE);
                run("measured", source, Width::Measured);
                run("known", source, Width::Exact);
            },
            Self::Band => {
                if let Some(old) = before {
                    run("before", &old, Width::Exact);
                }
                run("exact", SOURCE, Width::Exact);
                run("band", SOURCE, Width::Band);
            },
        }
    }

    pub(crate) fn samples(
        self,
        host: &str,
        version: &str,
        mut resize: impl FnMut(i64) -> (std::time::Duration, std::time::Duration, usize),
    ) {
        let pairs: &[(i64, i64)] = match self {
            Self::First => &[(241, 241), (240, 241), (239, 240)],
            Self::Band => &[(241, 241), (240, 241), (238, 239), (239, 240)],
        };
        for &(low, high) in pairs {
            for i in 0..60 {
                let width = if i % 2 == 0 {
                    low
                } else {
                    high
                };
                let (first, both, views) = resize(width);
                if i >= 10 {
                    eprintln!(
                        "width-cost,{host},{version},{low},{high},{},{width},{},{},{views}",
                        i - 10,
                        first.as_nanos(),
                        both.as_nanos()
                    );
                }
            }
        }
    }
}
