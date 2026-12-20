//! Git reads these rules outside the non-recursive directory watches.
//! On the provider thread, check metadata on the existing tick so a change
//! triggers a scan even when no project file was touched.
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

#[derive(Default)]
pub(super) struct Rules {
    pub(super) root: Option<PathBuf>,
    files: Vec<RuleFile>,
}

struct RuleFile {
    path: PathBuf,
    stamp: Option<(SystemTime, u64)>,
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let info = path.metadata().ok()?;
    Some((info.modified().ok()?, info.len()))
}

fn git_path(root: &Path, args: &[&str]) -> Option<PathBuf> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let path = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim_end_matches(['\r', '\n']);
    (output.status.success() && !path.is_empty()).then(|| root.join(path))
}

fn default_global() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(config.join("git/ignore"))
}

impl Rules {
    pub(super) fn for_root(root: Option<&Path>) -> Self {
        let mut rules = Self {
            root: root.map(Path::to_owned),
            files: Vec::new(),
        };
        let Some(repo) = root.and_then(moonframe_providers::repository) else {
            return rules;
        };
        // A linked worktree's .git is a file. Ask Git for the shared location.
        let local = git_path(&repo, &["rev-parse", "--git-path", "info/exclude"]);
        let global = git_path(&repo, &["config", "--path", "--get", "core.excludesFile"])
            .or_else(default_global);
        for path in [local, global].into_iter().flatten() {
            rules.files.push(RuleFile {
                stamp: stamp(&path),
                path,
            });
        }
        rules
    }

    pub(super) fn changed(&mut self) -> bool {
        let mut changed = false;
        for file in &mut self.files {
            let next = stamp(&file.path);
            changed |= next != file.stamp;
            file.stamp = next;
        }
        changed
    }
}
