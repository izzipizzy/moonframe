//! File access is a separate host grant. Only a main-window pick from
//! the built-in DevTools can select a project file for the worker.
use {
    crate::{Ui, inspect::Crumb},
    moonframe_core::{DEVTOOLS, Data, Devtools, Workspace},
    moonframe_providers::source_files::SourceFiles,
    rune::Tx,
    std::path::{Component, Path, PathBuf},
};

pub(crate) struct Access {
    project: PathBuf,
    tools: PathBuf,
    selected: Option<PathBuf>,
    wake: Option<Box<dyn Fn() + Send>>,
    worker: Option<SourceFiles>,
}

impl Access {
    fn trusted(&self, ws: &Workspace) -> bool {
        ws.slot(DEVTOOLS)
            .is_some_and(|slot| slot.error().is_none() && slot.source() == Some(&self.tools))
            && ws.roots().in_app_layer(&self.tools)
            && ws.roots().app_layers().any(|root| root == self.project)
    }

    fn allows(&self, ws: &Workspace, file: &Path) -> bool {
        file.starts_with(&self.project)
            && file.extension().is_some_and(|ext| ext == "luau")
            && !file.components().any(|part| part == Component::ParentDir)
            && ws.roots().in_app_layer(file)
    }

    fn submit(&mut self, request: Devtools) -> Result<(), Data> {
        if let Some(wake) = self.wake.take() {
            self.worker = SourceFiles::new(vec![self.project.clone()], |_| None, wake).ok();
        }
        self.worker
            .as_ref()
            .ok_or_else(|| SourceFiles::unavailable(&request))?
            .submit(request)
    }
}

impl Ui {
    pub(crate) fn enable_source_files(
        &mut self,
        project: PathBuf,
        post: impl Fn(fn(&mut Ui, &mut Tx) -> bool) + Send + 'static,
    ) {
        if cfg!(feature = "sealed")
            || !self.is_main()
            || !project.is_absolute()
            || project
                .components()
                .any(|part| part == Component::ParentDir)
        {
            return;
        }
        let Some(tools) = self
            .workspace()
            .roots()
            .app_layers()
            .next()
            .map(|root| root.join("mods/devtools/main.luau"))
        else {
            return;
        };
        let access = Access {
            project,
            tools,
            selected: None,
            wake: Some(Box::new(move || post(Self::source_reply))),
            worker: None,
        };
        if access.trusted(&self.workspace()) {
            self.source_access = Some(access);
        }
    }

    pub(crate) fn select_source(&mut self, crumb: &Crumb, at: &str, report: &str) {
        let Some(access) = &mut self.source_access else {
            return;
        };
        let mut ws = self.shared.workspace_mut();
        let Some(file) = ws.slot(&crumb.owner).and_then(|slot| slot.source()) else {
            return;
        };
        if !access.trusted(&ws) || !access.allows(&ws, file) {
            return;
        }
        let Some(path) = file.to_str() else {
            return;
        };
        access.selected = Some(file.to_owned());
        let selection = Data::map([
            ("element", crumb.element.as_str().into()),
            ("mod", crumb.owner.as_str().into()),
            ("file", path.into()),
            ("at", at.into()),
            (
                "line",
                crumb
                    .line
                    .map_or(Data::Nil, |line| Data::Integer(line.into())),
            ),
            ("report", report.into()),
        ]);
        ws.app_topic("selection", DEVTOOLS, selection);
    }

    pub(crate) fn source_request(&mut self, from: &str, request: Devtools) -> bool {
        let path = match &request {
            Devtools::Read { path, .. } | Devtools::Save { path, .. } => Path::new(path),
            _ => return false,
        };
        if from != DEVTOOLS {
            return false;
        }
        let Some(access) = &mut self.source_access else {
            return false;
        };
        let allowed = {
            let ws = self.shared.workspace_mut();
            if !access.trusted(&ws) {
                return false;
            }
            access.selected.as_deref() == Some(path) && access.allows(&ws, path)
        };
        let reply = if allowed {
            match access.submit(request) {
                Ok(()) => return false,
                Err(reply) => reply,
            }
        } else {
            SourceFiles::unavailable(&request)
        };
        self.send(DEVTOOLS, DEVTOOLS, reply);
        true
    }

    fn source_reply(&mut self, _: &mut Tx) -> bool {
        let Some(access) = &self.source_access else {
            return false;
        };
        let Some(reply) = access.worker.as_ref().and_then(SourceFiles::try_recv) else {
            return false;
        };
        // The watcher can reload a different DevTools while a read is in
        // flight. Never hand that replacement a reply, even under the same name.
        if !access.trusted(&self.workspace()) {
            self.source_access = None;
            return false;
        }
        if reply.get("path").and_then(Data::as_str).map(Path::new) != access.selected.as_deref() {
            return false;
        }
        self.send(DEVTOOLS, DEVTOOLS, reply);
        true
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{Moonframe, Ui},
        moonframe_core::{AppLayer, DEVTOOLS, Roots},
        std::{fs, path::Path},
    };

    #[test]
    fn access_requires_opt_in_an_app_root_and_an_unsealed_build() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("main.luau"),
            "return mod {view=function() return ui.text 'test' end}",
        )
        .unwrap();
        let roots = Roots::bundled(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
            vec![],
            AppLayer {
                path: dir.path().into(),
                keep: vec![DEVTOOLS.into()],
            },
        );
        let mut ui = Ui::open(roots, None);
        Moonframe::new("test").configure_source_files(&mut ui, |_| unreachable!());
        assert!(ui.source_access.is_none());
        for denied in [Path::new("."), dir.path().parent().unwrap()] {
            Moonframe::new("test")
                .devtools_source(denied)
                .configure_source_files(&mut ui, |_| unreachable!());
            assert!(ui.source_access.is_none());
        }
        Moonframe::new("test")
            .devtools_source(dir.path())
            .configure_source_files(&mut ui, |_| unreachable!());
        assert_eq!(ui.source_access.is_none(), cfg!(feature = "sealed"));
        if let Some(access) = &ui.source_access {
            assert!(access.worker.is_none());
            assert!(access.selected.is_none());
        }
    }
}
