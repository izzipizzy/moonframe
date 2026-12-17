//! Promote only a file-exchange writer's explicit file drags. Resolve
//! multi-selection once, as the pointer leaves the window. A memoized row
//! need not capture every other selected path or query the filesystem.
use {
    gpui_kit::{ExternalDragPayload, FileDragPaths},
    moonframe_core::{Data, Workspace},
    std::path::PathBuf,
};

pub(super) fn payload(
    workspace: &Workspace,
    owner: &str,
    carry: &Data,
) -> Option<ExternalDragPayload> {
    let fs = workspace.host_value("fs")?;
    if fs.get("file_exchange")?.as_str()? != owner || !carry.get("file_drag")?.as_bool()? {
        return None;
    }
    let source = carry.get("move_path")?.as_str()?;
    let directory = carry.get("directory")?.as_bool()?;
    let selection = workspace.slot(owner)?.state_field("selection")?;
    let first = entry(source.to_owned(), directory)?;
    let mut paths = vec![first];
    if let Data::Map(mut group) = selection
        && group.remove(source).is_some()
    {
        for (name, dir) in group {
            let item = entry(name, dir.as_bool()?)?;
            if item.0.parent() != paths.first()?.0.parent() {
                return None;
            }
            paths.push(item);
        }
    }
    Some(ExternalDragPayload::Files(FileDragPaths::new(paths)))
}

fn entry(name: String, directory: bool) -> Option<(PathBuf, bool)> {
    if name.contains('\0') {
        return None;
    }
    let path = PathBuf::from(name);
    (path.is_absolute() && path.file_name().is_some()).then_some((path, directory))
}

#[cfg(test)]
mod tests {
    use {
        crate::render::carry::files::payload,
        gpui_kit::ExternalDragPayload,
        moonframe_core::{Data, SHELL, Workspace},
        std::{fs, path::PathBuf},
    };

    #[test]
    fn file_drag_follows_live_selection_and_the_configured_owner() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = if cfg!(windows) {
            "C:/tmp"
        } else {
            "/tmp"
        };
        let file = PathBuf::from(root).join("a");
        fs::write(
            dir.path().join("main.luau"),
            r#"
            return mod {
                init = function() return { selection = { ["/tmp/folder"] = true, ["/tmp/a"] = false } } end,
                update = function() return { selection = { ["/tmp/b"] = false } } end,
                view = function() return ui.column {} end,
            }
        "#.replace("/tmp", root),
        )?;
        let mut app = Workspace::open(dir.path(), false);
        let carry = Data::map([
            ("move_path", format!("{root}/a").into()),
            ("directory", false.into()),
            ("file_drag", true.into()),
        ]);
        assert!(payload(&app, SHELL, &carry).is_none());
        app.set_host("fs", Data::map([("file_exchange", SHELL.into())]));
        assert!(payload(&app, "other", &carry).is_none());
        let files = |app: &Workspace| {
            let Some(ExternalDragPayload::Files(files)) = payload(app, SHELL, &carry) else {
                panic!("file payload missing")
            };
            files
        };
        assert_eq!(files(&app).entries(), &[
            (file.clone(), false),
            (PathBuf::from(root).join("folder"), true)
        ]);
        app.send(SHELL, SHELL, "clear".into());
        assert_eq!(files(&app).entries(), &[(file, false)]);
        Ok(())
    }
}
