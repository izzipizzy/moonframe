//! Immutable directories. Only rows requested by a Luau view cross into
//! the VM. A filtered result stores indices into the original directories.
use {
    moonframe_core::{Data, ListSource, SharedList},
    moonframe_providers::latest::Revision,
    std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        io::{self, Write as _},
        path::Path,
        process::{Command, Stdio},
        sync::Arc,
        thread,
    },
};

#[derive(Debug, PartialEq)]
struct Entry {
    name: String,
    folded: String,
    dir: bool,
    size: Option<i64>,
    ignored: bool,
}

#[derive(Debug, PartialEq)]
pub(super) struct Folder {
    relative: String,
    rows: Vec<Entry>,
}

impl Folder {
    pub(super) fn list(self: &Arc<Self>) -> Data {
        SharedList::new(self.clone()).into()
    }

    pub(super) fn directory_index(&self, name: &str) -> Option<usize> {
        let folded = name.to_lowercase();
        self.rows
            .binary_search_by(|row| {
                if !row.dir {
                    return std::cmp::Ordering::Greater;
                }
                row.folded
                    .cmp(&folded)
                    .then_with(|| row.name.as_str().cmp(name))
            })
            .ok()
    }

    pub(super) fn read(
        root: &Path,
        relative: &str,
        dir: &Path,
        git: bool,
        sizes: bool,
        rev: &Revision,
    ) -> io::Result<Self> {
        let mut rows = Vec::new();
        for item in fs::read_dir(dir)? {
            if rev.cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let item = item?;
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if name == ".DS_Store" || name.eq_ignore_ascii_case(".git") || name.contains('\n') {
                continue;
            }
            let Ok(kind) = item.file_type() else {
                continue;
            };
            let directory = kind.is_dir() || (kind.is_symlink() && item.path().is_dir());
            let size = if sizes && kind.is_file() {
                item.metadata()
                    .ok()
                    .and_then(|meta| i64::try_from(meta.len()).ok())
            } else {
                None
            };
            rows.push(Entry {
                folded: name.to_lowercase(),
                name,
                dir: directory,
                size,
                ignored: false,
            });
        }
        rows.sort_unstable_by(|a, b| {
            b.dir
                .cmp(&a.dir)
                .then_with(|| a.folded.cmp(&b.folded))
                .then_with(|| a.name.cmp(&b.name))
        });
        if git && !rev.cancelled() {
            mark_ignored(root, relative, &mut rows);
        }
        Ok(Self {
            relative: relative.to_owned(),
            rows,
        })
    }
}

impl ListSource for Folder {
    fn len(&self) -> usize {
        self.rows.len()
    }

    // Each publication owns immutable rows.
    fn revision(&self) -> u64 {
        0
    }

    fn get(&self, index: usize) -> Option<Data> {
        let row = self.rows.get(index)?;
        let mut data = BTreeMap::from([
            ("name".to_owned(), Data::String(row.name.clone())),
            ("dir".to_owned(), Data::Bool(row.dir)),
            ("ignored".to_owned(), Data::Bool(row.ignored)),
        ]);
        if let Some(size) = row.size {
            data.insert("size".to_owned(), Data::Integer(size));
        }
        Some(Data::Map(data))
    }
}

// Drain stdout concurrently with stdin. With many ignored files either
// pipe can fill first.
fn mark_ignored(root: &Path, relative: &str, rows: &mut [Entry]) {
    if rows.is_empty() {
        return;
    }
    let mut input = Vec::new();
    for row in rows.iter() {
        if !relative.is_empty() {
            input.extend(relative.as_bytes());
            input.push(b'/');
        }
        input.extend(row.name.as_bytes());
        input.push(0);
    }
    let Ok(mut git) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "--stdin", "-z"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    let Some(mut stdin) = git.stdin.take() else {
        let _ = git.wait();
        return;
    };
    let Ok(writer) = thread::Builder::new()
        .name("files-ignore".into())
        .spawn(move || stdin.write_all(&input))
    else {
        let _ = git.wait();
        return;
    };
    let output = git.wait_with_output();
    let _ = writer.join();
    let Ok(output) = output else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let names = output
        .stdout
        .split(|&b| b == 0)
        .filter_map(|path| path.rsplit(|&b| b == b'/').next())
        .collect::<BTreeSet<_>>();
    for row in rows {
        row.ignored = names.contains(row.name.as_bytes());
    }
}

#[derive(Debug, Default)]
struct Matches(Vec<(Arc<Folder>, usize)>);

impl ListSource for Matches {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn revision(&self) -> u64 {
        0
    }

    fn get(&self, index: usize) -> Option<Data> {
        let (folder, i) = self.0.get(index)?;
        let mut row = folder.get(*i)?;
        if let Data::Map(fields) = &mut row {
            fields.insert("parent".into(), Data::String(folder.relative.clone()));
        }
        Some(row)
    }
}

pub(super) fn matching(
    dirs: &BTreeMap<String, Arc<Folder>>,
    open: &BTreeSet<String>,
    query: &str,
    rev: &Revision,
) -> Option<Data> {
    let query = query.to_lowercase();
    let mut found = Matches::default();
    // Iterative depth-first traversal, preserving the unfiltered tree order.
    let mut stack = vec![(dirs.get("")?, 0)];
    while let Some((folder, first)) = stack.pop() {
        for (index, row) in folder.rows.iter().enumerate().skip(first) {
            if rev.cancelled() {
                return None;
            }
            if row.folded.contains(&query) {
                found.0.push((folder.clone(), index));
            }
            if row.dir {
                let path = if folder.relative.is_empty() {
                    row.name.clone()
                } else {
                    format!("{}/{}", folder.relative, row.name)
                };
                if open.contains(&path)
                    && let Some(child) = dirs.get(&path)
                {
                    stack.push((folder, index + 1));
                    stack.push((child, 0));
                    break;
                }
            }
        }
    }
    Some(SharedList::new(Arc::new(found)).into())
}
