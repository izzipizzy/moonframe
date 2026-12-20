//! Bind a host's trusted component source to one action pick.
use crate::{CaptureError, CaptureGrant, ComponentCapture, InstanceOf, SemanticAction, Workspace};

impl ComponentCapture {
    /// Verify a request against the original pick and the current draw.
    /// The host supplies the component name and exact trusted source bytes
    /// independently of the request. Merely importing that file is insufficient.
    ///
    /// This checks only the picked instance, entirely in memory. Action
    /// permissions, peer review, disk freshness and approval remain separate.
    pub fn check_picked_component(
        &self,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        name: &str,
        before: &str,
        revision: &str,
        target: &SemanticAction,
    ) -> Result<(), CaptureError> {
        if grant.owner != self.owner
            || self.component.as_deref() != Some(name)
            || self.picked_action() != Some(target)
        {
            return Err(CaptureError::Denied);
        }
        if self.revision != revision {
            return Err(CaptureError::Stale);
        }
        if !ws.scopes.is_empty() {
            return Err(CaptureError::Unsupported);
        }

        // The picker already verified a unique public action. The exact
        // draw, including that control, must still belong to the same VM.
        let slot = self.review_slot(ws, grant)?;
        if !matches!(
            ws.instances.get(&self.owner).map(|mounted| &mounted.of),
            Some(InstanceOf::Component(live)) if live == name
        ) {
            return Err(CaptureError::Stale);
        }
        let (path, source) = ws.library.loaded_source(name).ok_or(CaptureError::Stale)?;
        if slot.source() != Some(path)
            || source != before
            || self.library.loaded_source(name) != Some((path, before))
        {
            return Err(CaptureError::Stale);
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{
            CaptureError, CaptureGrant, CapturePicker, ComponentCapture, Data, SHELL,
            SemanticAction, Workspace,
        },
        std::{cell::Cell, fs, path::Path, rc::Rc},
    };

    const NAME: &str = "command-palette";
    const GRANT: CaptureGrant<'static> = CaptureGrant {
        owner: "shell/command-palette#demo",
        inputs: &[],
    };
    const FILE: &str = "components/command-palette.luau";

    fn project() -> (tempfile::TempDir, Workspace, String) {
        let dir = tempfile::tempdir().unwrap();
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = dir.path();
        fs::create_dir(root.join("components")).unwrap();
        fs::copy(
            repo.join("scripts/explorer/authoring/palette/parent.luau"),
            root.join("main.luau"),
        )
        .unwrap();
        for file in [
            FILE,
            "components/kbd.luau",
            "components/key-hints.luau",
            "style.luau",
        ] {
            fs::copy(repo.join("app").join(file), root.join(file)).unwrap();
        }
        let before = fs::read_to_string(root.join(FILE)).unwrap();
        let ws = Workspace::open(root, false);
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        (dir, ws, before)
    }

    fn run_b() -> SemanticAction {
        SemanticAction {
            action: "demo.choose".into(),
            id: "b".into(),
        }
    }

    fn pick(ws: &mut Workspace, grant: CaptureGrant<'_>) -> ComponentCapture {
        let receipt = Rc::new(Cell::new(None));
        let result = receipt.clone();
        ws.arm_capture(CapturePicker::new(grant, move |r| result.set(Some(r))).with_action());
        let token = ws.capture_pick_revision(grant.owner).unwrap();
        ws.finish_capture_pick_with_action(|_| Some((grant.owner.into(), Some((token, run_b())))));
        receipt.take().unwrap().unwrap()
    }

    fn check(saved: &ComponentCapture, ws: &Workspace, before: &str) -> Result<(), CaptureError> {
        saved.check_picked_component(ws, GRANT, NAME, before, saved.revision(), &run_b())
    }

    #[test]
    fn exact_disabled_pick_needs_no_files_and_cannot_be_retargeted() {
        let (dir, mut ws, before) = project();
        let saved = pick(&mut ws, GRANT);
        let rev = saved.revision();
        let direct = ws.capture_component(GRANT.owner, rev, GRANT).unwrap();
        dir.close().unwrap();
        let draws = ws.views_run();
        assert_eq!(check(&saved, &ws, &before), Ok(()));
        assert_eq!(check(&direct, &ws, &before), Err(CaptureError::Denied));
        let other = SemanticAction {
            id: "a".into(),
            ..run_b()
        };
        let renamed = SemanticAction {
            action: "other.choose".into(),
            ..run_b()
        };
        for target in [other, renamed] {
            assert_eq!(
                saved.check_picked_component(&ws, GRANT, NAME, &before, rev, &target),
                Err(CaptureError::Denied)
            );
        }
        assert_eq!(
            saved.check_picked_component(&ws, GRANT, "kbd", &before, rev, &run_b()),
            Err(CaptureError::Denied)
        );
        assert_eq!(
            saved.check_picked_component(&ws, GRANT, NAME, &before, "wrong", &run_b()),
            Err(CaptureError::Stale)
        );
        assert_eq!(ws.views_run(), draws);
    }

    #[test]
    fn new_input_invalidates_the_pick_even_if_the_command_survives() {
        let (_dir, mut ws, before) = project();
        let old = pick(&mut ws, GRANT);
        ws.send(SHELL, SHELL, Data::from("flip"));
        let fresh = pick(&mut ws, GRANT);
        assert_ne!(old.revision(), fresh.revision());
        assert_eq!(check(&old, &ws, &before), Err(CaptureError::Stale));
        assert_eq!(
            old.check_picked_component(&ws, GRANT, NAME, &before, fresh.revision(), &run_b()),
            Err(CaptureError::Stale)
        );
        assert_eq!(check(&fresh, &ws, &before), Ok(()));
    }

    #[test]
    fn identical_owner_in_another_workspace_and_swapped_source_fail_closed() {
        let (dir, mut ws, before) = project();
        let original = pick(&mut ws, GRANT);
        let other = Workspace::open(dir.path(), false);
        assert_eq!(check(&original, &other, &before), Err(CaptureError::Stale));
        let swapped = format!("{before}\n");
        assert_eq!(check(&original, &ws, &swapped), Err(CaptureError::Stale));
        fs::write(dir.path().join(FILE), &swapped).unwrap();
        ws.reload();
        let fresh = pick(&mut ws, GRANT);
        assert_eq!(check(&original, &ws, &before), Err(CaptureError::Stale));
        assert_eq!(check(&fresh, &ws, &before), Err(CaptureError::Stale));
        assert_eq!(check(&fresh, &ws, &swapped), Ok(()));
    }

    #[test]
    fn same_action_in_an_importer_or_sibling_cannot_borrow_the_grant() {
        let (dir, mut ws, before) = project();
        fs::write(
            dir.path().join("main.luau"),
            r#"local palette = use "command-palette"
            return mod {view=function()
                local commands = {{id="b", action="demo.choose", label="Run B", disabled=true}}
                return ui.column {
                    ui.action("demo.choose", "b", ui.button {"Run B"}),
                    palette {id="demo", open=true, commands=commands},
                    palette {id="other", open=true, commands=commands},
                }
            end}"#,
        )
        .unwrap();
        ws.reload();
        let parent = CaptureGrant {
            owner: SHELL,
            inputs: &[],
        };
        let sibling = CaptureGrant {
            owner: "shell/command-palette#other",
            inputs: &["looks"],
        };
        let parent_pick = pick(&mut ws, parent);
        assert_eq!(
            parent_pick.check_picked_component(
                &ws,
                parent,
                NAME,
                &before,
                parent_pick.revision(),
                &run_b()
            ),
            Err(CaptureError::Denied)
        );
        let other = pick(&mut ws, sibling);
        assert_eq!(check(&other, &ws, &before), Err(CaptureError::Denied));
        let revoked = CaptureGrant {
            inputs: &[],
            ..sibling
        };
        assert_eq!(
            other.check_picked_component(&ws, revoked, NAME, &before, other.revision(), &run_b()),
            Err(CaptureError::Denied)
        );
        assert_eq!(
            other.check_picked_component(&ws, sibling, NAME, &before, other.revision(), &run_b()),
            Ok(())
        );
    }
}
