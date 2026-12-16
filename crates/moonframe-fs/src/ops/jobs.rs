//! FIFO file jobs. Validate the batch before writing. Only the unfinished
//! sources and their original identities can re-enter the queue on retry.
use {
    crate::{
        FileServices,
        operations::{Decision, Finished, Meter, Task},
        ops::{
            duplicate_with, entry_exists,
            history::{Folder, History, Identity},
            mkdir, relocate, rename,
            transfer::{preflight, rename_exclusive, stage_copy},
            trash_items, trash_sources, unique_path,
        },
        workers::{Event, Transfer, move_receipt},
    },
    moonframe_core::Data,
    std::{
        io,
        path::{Path, PathBuf},
        sync::mpsc::Sender,
    },
};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Copy,
    Move,
    Trash,
    Duplicate,
}

#[derive(Clone)]
struct Source {
    path: PathBuf,
    identity: Identity,
}

impl Source {
    fn new(path: PathBuf) -> Result<Self, String> {
        let identity =
            Identity::read(&path).ok_or_else(|| format!("Cannot verify {}", path.display()))?;
        Ok(Self { path, identity })
    }

    fn validate(&self) -> Result<(), String> {
        if Identity::read(&self.path).as_ref() != Some(&self.identity) {
            return Err(format!("Item changed: {}", self.path.display()));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Retry {
    kind: Kind,
    sources: Vec<Source>,
    dest: PathBuf,
    folder: Option<Folder>,
    ticket: Option<u64>,
}

impl Retry {
    fn new(
        kind: Kind,
        paths: &[PathBuf],
        dest: PathBuf,
        ticket: Option<u64>,
    ) -> Result<Self, String> {
        let paths = match kind {
            Kind::Trash => trash_sources(paths, &dest)?,
            Kind::Duplicate => crate::ops::transfer::normalize_sources(paths)?,
            Kind::Copy => preflight(paths, &dest, "copy")?,
            Kind::Move => preflight(paths, &dest, "move")?,
        };
        let sources = paths
            .into_iter()
            .map(Source::new)
            .collect::<Result<_, _>>()?;
        let folder = if matches!(kind, Kind::Copy | Kind::Move) {
            Some(Folder::of(&dest.join("item")).ok_or("Destination not found")?)
        } else {
            None
        };
        Ok(Self {
            kind,
            sources,
            dest,
            folder,
            ticket,
        })
    }

    fn validate(&self, item: &Source) -> Result<(), String> {
        item.validate()?;
        if self.folder.is_some() && Folder::of(&self.dest.join("item")) != self.folder {
            return Err("Destination folder changed".into());
        }
        Ok(())
    }
}

struct Runner<'a> {
    history: &'a mut History,
    meter: Meter,
    services: Option<FileServices>,
    trash: PathBuf,
    retry: Option<Retry>,
    moved: Vec<(PathBuf, PathBuf)>,
    ticket: Option<u64>,
    // A published cross-volume copy with incomplete cleanup needs manual
    // reconciliation. Repeating the move would create another copy.
    reconcile: bool,
}

fn trash_one(services: Option<FileServices>, trash: &Path, src: &Path) -> Result<PathBuf, String> {
    if let Some(services) = services {
        return (services.trash)(src);
    }
    trash_items(&[src.to_owned()], trash)?
        .pop()
        .ok_or_else(|| "Already in Trash".into())
}

impl Runner<'_> {
    fn one(&mut self, batch: &Retry, item: &Source) -> Result<Option<PathBuf>, String> {
        batch.validate(item)?;
        let src = &item.path;
        match batch.kind {
            Kind::Trash => return trash_one(self.services, &self.trash, src).map(Some),
            Kind::Duplicate => return duplicate_with(src, &mut self.meter).map(Some),
            Kind::Move if src.parent() == Some(&batch.dest) => return Ok(None),
            _ => {},
        }
        let name = src
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("Invalid filename")?;
        let mut dst = batch.dest.join(name);
        let mut replace_file = None;
        if entry_exists(&dst) {
            if src == &dst {
                dst = unique_path(&batch.dest, name);
            } else {
                let occupant = Source::new(dst.clone())?;
                // Never replace a tree, a link, or another name for the same file.
                let replace = occupant.identity != item.identity
                    && src.symlink_metadata().is_ok_and(|m| m.is_file())
                    && dst.symlink_metadata().is_ok_and(|m| m.is_file());
                let decision = self.meter.conflict(replace)?;
                batch.validate(item)?;
                match decision {
                    Decision::Skip => return Ok(None),
                    Decision::Keep => dst = unique_path(&batch.dest, name),
                    Decision::Replace if replace => {
                        replace_file = Some(occupant);
                    },
                    Decision::Replace => return Err("Cannot replace this item".into()),
                }
            }
        }
        let mut previous = None;
        let mut backup = || -> Result<(), String> {
            if let Some(occupant) = &replace_file {
                batch.validate(item)?;
                occupant.validate()?;
                previous = Some(trash_one(self.services, &self.trash, &dst)?);
            }
            Ok(())
        };
        let result = if batch.kind == Kind::Move {
            backup()?;
            match rename_exclusive(src, &dst) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                    relocate::relocate(src, &dst, &mut self.meter).inspect_err(|_| {
                        self.reconcile = entry_exists(&dst);
                    })
                },
                Err(e) => Err(format!("Move {}: {e}", src.display())),
            }
        } else {
            stage_copy(src, &dst, &mut self.meter, |staged| {
                backup().map_err(io::Error::other)?;
                rename_exclusive(staged, &dst)
            })
            .map_err(|e| format!("Copy {}: {e}", src.display()))
        };
        if let Some(backup) = previous {
            if let Err(error) = result {
                return match rename_exclusive(&backup, &dst) {
                    Ok(()) => Err(error),
                    Err(e) => {
                        self.reconcile = true;
                        Err(format!(
                            "{error}. Previous file kept at {}: {e}",
                            backup.display()
                        ))
                    },
                };
            }
            if let Err(error) = self.history.record_trash(&[(dst.clone(), backup)]) {
                // The new item has already been published. Never retry it.
                self.reconcile = true;
                return Err(error);
            }
        }
        result?;
        Ok(Some(dst))
    }

    fn batch(&mut self, mut batch: Retry) -> Result<(), String> {
        self.ticket = batch.ticket;
        self.meter.total = batch.sources.len();
        self.meter.destination = batch.dest.to_string_lossy().into_owned();
        self.meter.action = match batch.kind {
            Kind::Copy => "Copy",
            Kind::Move => "Move",
            Kind::Duplicate => "Duplicate",
            Kind::Trash => "Trash",
        };
        let mut failure = None;
        let mut remaining = Vec::new();
        for item in &batch.sources {
            let path = &item.path;
            if failure.is_some() || self.meter.cancelled() {
                remaining.push(item.clone());
                self.meter.record(path, None, "Not started");
                continue;
            }
            self.meter.name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let result = self
                .meter
                .advance(0)
                .map_err(|e| e.to_string())
                .and_then(|()| self.one(&batch, item));
            match result {
                Ok(Some(target)) => {
                    self.meter.completed += 1;
                    self.meter.record(path, Some(&target), "Done");
                    if matches!(batch.kind, Kind::Move | Kind::Trash) {
                        self.moved.push((path.clone(), target));
                    }
                },
                Ok(None) => {
                    self.meter.skipped += 1;
                    self.meter.record(path, None, "Skipped");
                },
                Err(e) => {
                    self.meter.record(path, None, &e);
                    if !self.reconcile {
                        remaining.push(item.clone());
                    }
                    failure = Some(e);
                },
            }
        }
        if !remaining.is_empty() {
            batch.sources = remaining;
            self.retry = Some(batch.clone());
        }
        if !self.moved.is_empty() {
            if batch.kind == Kind::Trash {
                self.history.record_trash(&self.moved)?;
            } else {
                self.history.record(&self.moved);
            }
        } else if self.meter.completed > 0 {
            self.history.boundary();
        }
        if self.meter.cancelled() && !self.reconcile {
            return Ok(());
        }
        if let Some(e) = failure {
            return Err(format!(
                "{} of {} completed. {e}",
                self.meter.completed, self.meter.total
            ));
        }
        Ok(())
    }

    fn run(&mut self, transfer: Transfer) -> Result<(), String> {
        let batch = match transfer {
            Transfer::Drop(paths, dest) => return self.run(Transfer::for_drop(paths, dest)),
            Transfer::Copy(paths, dest) => Retry::new(Kind::Copy, &paths, dest, None)?,
            Transfer::Move(paths, dest, ticket) => {
                self.ticket = ticket;
                Retry::new(Kind::Move, &paths, dest, ticket)?
            },
            Transfer::Trash(paths) => Retry::new(Kind::Trash, &paths, self.trash.clone(), None)?,
            Transfer::Duplicate(paths) => {
                Retry::new(Kind::Duplicate, &paths, PathBuf::new(), None)?
            },
            Transfer::Retry(batch) => batch,
            Transfer::PutBack(paths) => return self.history.put_back(&paths),
            Transfer::Replay(redo) => return self.history.replay(redo),
            Transfer::Rename(path, name) => {
                let target = rename(&path, &name)?;
                if path != target {
                    self.history.record(&[(path, target)]);
                }
                return Ok(());
            },
            Transfer::MakeFolder(parent, name) => {
                mkdir(&parent, name.as_deref())?;
                self.history.boundary();
                return Ok(());
            },
        };
        self.batch(batch)
    }
}

pub(crate) fn execute(
    task: Task,
    history: &mut History,
    services: Option<FileServices>,
    events: Sender<Event>,
) -> Event {
    let meter = Meter::new(&task, events);
    let mut runner = Runner {
        history,
        services,
        meter,
        trash: task.trash,
        retry: None,
        moved: Vec::new(),
        ticket: None,
        reconcile: false,
    };
    let result = runner.run(task.transfer);
    let receipt = runner.ticket.map(|id| {
        let mut receipt = move_receipt(id, runner.moved);
        if let Data::Map(fields) = &mut receipt {
            fields.insert("job".into(), task.id.into());
        }
        receipt
    });
    let phase = if result.is_err() {
        "failed"
    } else if runner.meter.cancelled() {
        "canceled"
    } else {
        "complete"
    };
    let summary = if runner.meter.total > 0 {
        runner.meter.finish(phase, runner.retry.is_some())
    } else {
        Data::Nil
    };
    Event::Transferred(Box::new(Finished {
        id: task.id,
        result,
        receipt,
        retry: runner.retry,
        summary,
        trash_count: history.trash_count(),
    }))
}

#[cfg(test)]
pub(crate) fn test_transfer(
    sources: &[PathBuf],
    dest: &Path,
    moving: bool,
    moved: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    let mut history = History::default();
    let mut runner = Runner {
        history: &mut history,
        services: None,
        meter: Meter::default(),
        trash: PathBuf::new(),
        retry: None,
        moved: Vec::new(),
        ticket: None,
        reconcile: false,
    };
    let batch = Retry::new(
        if moving {
            Kind::Move
        } else {
            Kind::Copy
        },
        sources,
        dest.into(),
        None,
    )?;
    let result = runner.batch(batch);
    *moved = runner.moved;
    result
}
