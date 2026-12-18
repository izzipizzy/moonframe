//! One warm workspace. Resolve the current click before timing dispatch,
//! then check the installed rows and logical selection outside the timer.
use {
    crate::{Live, OWNER, Result, workspace},
    moonframe_core::{
        Acting, Data, ListWindow, Node, SemanticAction, ViewAct, ViewCause, ViewWork, Workspace,
    },
    std::{fs, io::Write, path::Path, time::Instant},
};

const VISIBLE: usize = ListWindow::FIRST.len;
const FILES: usize = 2 * VISIBLE;
const OLD: &str = "file-000.txt";

fn name(row: usize) -> String {
    format!("file-{row:03}.txt")
}

fn target(root: &str, file: &str) -> SemanticAction {
    SemanticAction {
        action: "explorer.select".into(),
        id: format!("{root}/{file}"),
    }
}

fn install(ws: &mut Workspace, dir: &Path) -> Result<()> {
    let files = Live::start(dir)?.next()?;
    let Some(Data::VirtualList(rows)) = files.get("dirs").and_then(|dirs| dirs.get("")) else {
        return Err("expected native virtual directory".into());
    };
    if rows.len() != FILES {
        return Err("incomplete fixture listing".into());
    }
    ws.set_host("files", files);
    Ok(())
}

fn check_selection(ws: &Workspace, root: &str, selected: usize) -> Result<()> {
    let state = ws
        .slot(OWNER)
        .and_then(|slot| slot.state())
        .ok_or("missing Explorer state")??;
    if state.get("selectedRoot").and_then(Data::as_str) != Some(root)
        || state.get("selected").and_then(Data::as_str) != Some(name(selected).as_str())
    {
        return Err(format!("expected logical selection at row {selected}").into());
    }
    check_rows(ws, root, Some(selected))
}

fn check_rows(ws: &Workspace, root: &str, selected: Option<usize>) -> Result<()> {
    let list = ws.list(OWNER, "tree").ok_or("missing tree")?;
    if list.count != FILES || list.start != 0 || list.rows.len() != VISIBLE {
        return Err("Explorer window changed".into());
    }
    for (index, node) in list.rows.iter().enumerate() {
        let row = index + 1;
        if node.semantic_action() != Some(&target(root, &name(row)))
            || !matches!(node, Node::Stack(stack) if stack.selected == (Some(row) == selected))
        {
            return Err(format!("wrong identity or highlight at row {row}").into());
        }
    }
    Ok(())
}

fn fixture() -> Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    for row in 2..=FILES {
        fs::write(dir.path().join(name(row)), "")?;
    }
    fs::write(dir.path().join(OLD), "")?;
    Ok(dir)
}

pub(crate) fn benchmark(mut out: impl Write) -> Result<()> {
    let dir = fixture()?;
    let path = dir.path().canonicalize()?;
    let root = path.to_str().ok_or("expected UTF-8 fixture path")?;
    let (_app, mut ws) = workspace()?;
    install(&mut ws, &path)?;
    let stale = target(root, OLD).reference(OWNER);
    crate::click(&mut ws, &stale)?;
    // Same directory, length and list revision, different immutable source.
    fs::rename(path.join(OLD), path.join(name(1)))?;
    install(&mut ws, &path)?;
    crate::reveal(&mut ws, VISIBLE + 1)?;
    crate::reveal(&mut ws, 1)?;
    if ws
        .view_act(OWNER, &|n| n == OWNER, &stale, &ViewAct::Click)
        .is_ok()
    {
        return Err("renamed file still clickable after refill".into());
    }
    check_rows(&ws, root, None)?;
    let last = target(root, &name(VISIBLE)).reference(OWNER);
    crate::click(&mut ws, &last)?;
    check_selection(&ws, root, VISIBLE)?;
    ws.trace_view(OWNER, true);
    writeln!(out, "sample,row,dispatch_ns,update_ns,view_ns,other_ns")?;
    for sample in 0..=30 {
        let row = if sample % 2 == 0 {
            1
        } else {
            VISIBLE
        };
        let reference = target(root, &name(row)).reference(OWNER);
        let Acting::Send { owner, action } =
            ws.view_act(OWNER, &|n| n == OWNER, &reference, &ViewAct::Click)?
        else {
            return Err("expected a selection message".into());
        };
        let start = Instant::now();
        let command = ws.dispatch(&owner, &action);
        let dispatch = start.elapsed();
        if command.is_some() || !ws.take_outbox().is_empty() || !ws.problems().is_empty() {
            return Err("selection caused unexpected effects or errors".into());
        }
        check_selection(&ws, root, row)?;
        let mut history = ws
            .slot(OWNER)
            .ok_or("missing Explorer")?
            .view_history()
            .skip(sample * 2);
        let (Some(update), Some(view), None) = (history.next(), history.next(), history.next())
        else {
            return Err("expected exactly two trace events per selection".into());
        };
        if !update.succeeded
            || update.work != ViewWork::Update
            || !view.succeeded
            || view.work != ViewWork::Draw(ViewCause::Update)
        {
            return Err(format!("expected update and full view, got {update:?}, {view:?}").into());
        }
        let other = dispatch
            .checked_sub(update.elapsed + view.elapsed)
            .ok_or("trace exceeds dispatch")?;
        writeln!(
            out,
            "{sample},{row},{},{},{},{}",
            dispatch.as_nanos(),
            update.elapsed.as_nanos(),
            view.elapsed.as_nanos(),
            other.as_nanos()
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        OWNER, Result, click,
        view_bench::{VISIBLE, benchmark, check_selection, fixture, install, name, target},
        workspace,
    };

    #[test]
    fn rejects_stale_rows_even_when_the_selected_file_matches() -> Result<()> {
        let dir = fixture()?;
        let path = dir.path().canonicalize()?;
        let root = path.to_str().ok_or("expected UTF-8 fixture path")?;
        let (_app, mut ws) = workspace()?;
        install(&mut ws, &path)?;
        click(&mut ws, &target(root, &name(VISIBLE)).reference(OWNER))?;
        assert_eq!(
            check_selection(&ws, root, VISIBLE).map_err(|error| error.to_string()),
            Err("wrong identity or highlight at row 1".into())
        );
        Ok(())
    }

    #[test]
    fn alternates_real_selections_and_accounts_for_each_dispatch() -> Result<()> {
        let mut csv = Vec::new();
        benchmark(&mut csv)?;
        let mut lines = std::str::from_utf8(&csv)?.lines();
        assert_eq!(
            lines.next(),
            Some("sample,row,dispatch_ns,update_ns,view_ns,other_ns")
        );
        for sample in 0..=30 {
            let fields = lines
                .next()
                .ok_or("missing sample")?
                .split(',')
                .map(str::parse::<u128>)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let [index, row, dispatch, update, view, other] = fields[..] else {
                return Err("wrong column count".into());
            };
            assert_eq!(index, sample);
            assert_eq!(
                row,
                if sample % 2 == 0 {
                    1
                } else {
                    VISIBLE as u128
                }
            );
            assert_eq!(dispatch, update + view + other);
        }
        assert!(lines.next().is_none());
        Ok(())
    }
}
