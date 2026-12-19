//! Resolve a native file offer once, when the drag leaves local handling.
//! Luau identifies the rows. Only the filesystem provider vouches for them.
use {
    crate::{DEMO, Data, Workspace},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf, is_separator},
    },
};

/// The dragged row first, then its selected siblings. Each flag marks a
/// directory or package. No new file access is granted to the drawing mod.
pub fn file_drag_paths(
    workspace: &Workspace,
    owner: &str,
    carry: &Data,
) -> Option<Vec<(PathBuf, bool)>> {
    let fs = workspace.host_value("fs")?;
    if owner.is_empty()
        || owner.starts_with(DEMO)
        || fs.get("file_exchange")?.as_str()? != owner
        || !carry.get("file_drag")?.as_bool()?
    {
        return None;
    }
    let source = carry.get("move_path")?.as_str()?;
    let directory = carry.get("directory")?.as_bool()?;
    let parent = parent_of(source)?;
    let entries = fs
        .get("directories")?
        .get(parent.to_str()?)?
        .get("entries")?;
    let slot = workspace.slot(owner)?;
    let mut group = match slot.state_field("selection")? {
        Data::Map(group) if group.contains_key(source) => group,
        Data::Map(_) | Data::Nil => BTreeMap::new(),
        Data::List(items) if items.is_empty() => BTreeMap::new(),
        _ => return None,
    };
    if let Some(flag) = group.insert(source.to_owned(), directory.into())
        && flag.as_bool()? != directory
    {
        return None;
    }
    let mut paths = vec![(PathBuf::from(source), directory)];
    for (name, dir) in &group {
        if name != source {
            if parent_of(name)? != parent {
                return None;
            }
            paths.push((PathBuf::from(name), dir.as_bool()?));
        }
    }

    // Cabinet's focused index is a hint only. Even a stale index must
    // match exact provider paths and kinds before any URL leaves the app.
    let focus = slot
        .state_field("index")
        .and_then(|n| usize::try_from(n.as_i64()?).ok()?.checked_sub(1));
    listed(entries, group, focus)?;
    Some(paths)
}

fn parent_of(name: &str) -> Option<&Path> {
    let path = Path::new(name);
    if !path.is_absolute()
        || name.contains('\0')
        || name.ends_with(is_separator)
        || name
            .split(is_separator)
            .any(|part| matches!(part, "." | ".."))
    {
        return None;
    }
    path.parent()
}

// Virtual rows are materialized on demand. Bound synchronous work on a
// pointer event, searching near the selection in very large directories.
const SEARCH_ROWS: usize = 1024;

fn listed(entries: &Data, mut pending: BTreeMap<String, Data>, focus: Option<usize>) -> Option<()> {
    let len = match entries {
        Data::VirtualList(rows) => rows.len(),
        Data::List(rows) => rows.len(),
        _ => return None,
    };
    let focus = focus.filter(|&i| i < len).unwrap_or(0);
    // Search outward from the focused row so adjacent ranges cost
    // roughly their own size, even at the end of a long listing.
    let nearby = (0..SEARCH_ROWS)
        .flat_map(|distance| {
            [
                focus.checked_add(distance).filter(|&i| i < len),
                focus.checked_sub(distance + 1),
            ]
        })
        .flatten()
        .take(len.min(SEARCH_ROWS));
    for i in nearby {
        let row;
        let entry = match entries {
            Data::VirtualList(rows) => {
                row = rows.get(i)?;
                &row
            },
            Data::List(rows) => rows.get(i)?,
            _ => return None,
        };
        if let Some(flag) = pending.remove(entry.get("path")?.as_str()?) {
            let dir = entry.get("dir")?.as_bool()?
                || entry.get("package").and_then(Data::as_bool) == Some(true);
            if flag.as_bool()? != dir {
                return None;
            }
            if pending.is_empty() {
                return Some(());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{ListSource, SHELL, SharedList},
        std::{fs, io, sync::Arc},
    };

    const ROOT: &str = if cfg!(windows) {
        "C:/tmp"
    } else {
        "/tmp"
    };

    #[derive(Debug)]
    struct Rows;
    impl ListSource for Rows {
        fn revision(&self) -> u64 {
            1
        }

        fn len(&self) -> usize {
            3
        }

        fn get(&self, i: usize) -> Option<Data> {
            let name = ["file", "app", "dir"].get(i)?;
            Some(Data::map([
                ("path", format!("{ROOT}/{name}").into()),
                ("dir", (i == 2).into()),
                ("package", (i == 1).into()),
            ]))
        }
    }

    #[test]
    fn long_virtual_listing_checks_only_nearby_rows() {
        #[derive(Debug)]
        struct Long;
        impl ListSource for Long {
            fn revision(&self) -> u64 {
                1
            }

            fn len(&self) -> usize {
                1_000_000
            }

            fn get(&self, i: usize) -> Option<Data> {
                assert!((899_999..=900_001).contains(&i));
                Some(Data::map([
                    ("path", i.to_string().into()),
                    ("dir", false.into()),
                ]))
            }
        }
        let entries = Data::VirtualList(SharedList::new(Arc::new(Long)));
        let group = (899_999..=900_001)
            .map(|i| (i.to_string(), false.into()))
            .collect();
        assert!(listed(&entries, group, Some(900_000)).is_some());
    }

    fn setup() -> io::Result<(tempfile::TempDir, Workspace)> {
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join("main.luau"),
            r#"
            return mod {
                init = function() return { selection = {}, index = 1 } end,
                update = function(state, msg) state.selection = msg end,
                view = function() return ui.column {} end,
            }
        "#,
        )?;
        let mut ws = Workspace::open(dir.path(), false);
        let entries = Data::VirtualList(SharedList::new(Arc::new(Rows)));
        ws.set_host(
            "fs",
            Data::map([
                ("file_exchange", SHELL.into()),
                (
                    "directories",
                    Data::map([(ROOT, Data::map([("entries", entries)]))]),
                ),
            ]),
        );
        Ok((dir, ws))
    }

    fn drag(name: &str, dir: bool) -> Data {
        Data::map([
            ("file_drag", true.into()),
            ("move_path", format!("{ROOT}/{name}").into()),
            ("directory", dir.into()),
        ])
    }

    #[test]
    fn dragged_row_leads_live_selected_siblings_only() -> io::Result<()> {
        let (_dir, mut ws) = setup()?;
        let file = drag("file", false);
        let single = vec![(PathBuf::from(ROOT).join("file"), false)];
        assert_eq!(file_drag_paths(&ws, SHELL, &file), Some(single.clone()));
        ws.send(
            SHELL,
            SHELL,
            Data::map([
                (format!("{ROOT}/app"), true.into()),
                (format!("{ROOT}/file"), false.into()),
            ]),
        );
        assert_eq!(
            file_drag_paths(&ws, SHELL, &file),
            Some(vec![
                (PathBuf::from(ROOT).join("file"), false),
                (PathBuf::from(ROOT).join("app"), true),
            ])
        );
        assert_eq!(
            file_drag_paths(&ws, SHELL, &drag("dir", true)),
            Some(vec![(PathBuf::from(ROOT).join("dir"), true),])
        );
        ws.send(
            SHELL,
            SHELL,
            Data::map([(format!("{ROOT}/dir"), true.into())]),
        );
        assert_eq!(file_drag_paths(&ws, SHELL, &file), Some(single));
        Ok(())
    }

    #[test]
    fn denies_forged_paths_flags_and_missing_listing() -> io::Result<()> {
        let (_dir, mut ws) = setup()?;
        let file = drag("file", false);
        assert!(file_drag_paths(&ws, "other", &file).is_none());
        for invalid in [
            drag("file", true),
            drag("unlisted", false),
            drag("../file", false),
            drag("file\0other", false),
            drag("file/", false),
            drag("dir/other", false),
            Data::map([
                ("move_path", format!("{ROOT}/file").into()),
                ("directory", false.into()),
            ]),
        ] {
            assert!(file_drag_paths(&ws, SHELL, &invalid).is_none());
        }
        for (name, flag) in [
            ("dir/other", false.into()),
            ("unlisted", false.into()),
            ("dir", false.into()),
            ("app", "bad".into()),
        ] {
            ws.send(
                SHELL,
                SHELL,
                Data::map([
                    (format!("{ROOT}/file"), false.into()),
                    (format!("{ROOT}/{name}"), flag),
                ]),
            );
            assert!(file_drag_paths(&ws, SHELL, &file).is_none());
        }
        ws.send(
            SHELL,
            SHELL,
            Data::map([(format!("{ROOT}/file"), true.into())]),
        );
        assert!(file_drag_paths(&ws, SHELL, &file).is_none());
        ws.send(
            SHELL,
            SHELL,
            Data::map([(format!("{ROOT}/file"), false.into())]),
        );
        assert!(file_drag_paths(&ws, SHELL, &file).is_some());
        ws.set_host("fs", Data::map([("file_exchange", SHELL.into())]));
        assert!(file_drag_paths(&ws, SHELL, &file).is_none());
        Ok(())
    }
}
