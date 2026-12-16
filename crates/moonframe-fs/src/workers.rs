//! The coordinator alone publishes state. A slow disk, a preview and a large
//! copy cannot block each other. Browsing is latest-wins; writes are FIFO.
use {
    crate::{
        Provider,
        dir::{Entry, discover::discover},
        locations::available_space_label,
        ops::{copy_into, duplicate, move_into, trash_items},
        preview::read_preview,
    },
    moonframe_core::Data,
    moonframe_providers::{Handle, Native, to_json},
    serde_json::Value,
    std::{
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
            mpsc::{self, Sender, SyncSender},
        },
        thread,
    },
};

pub(super) enum Transfer {
    Copy(Vec<PathBuf>, PathBuf),
    Duplicate(PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Trash(Vec<PathBuf>, PathBuf),
}

impl Transfer {
    fn run(self) -> Result<(), String> {
        match self {
            Self::Copy(paths, dest) => copy_into(&paths, &dest).map(drop),
            Self::Duplicate(path) => duplicate(&path).map(drop),
            Self::Move(paths, dest) => move_into(&paths, &dest).map(drop),
            Self::Trash(paths, dest) => trash_items(&paths, &dest).map(drop),
        }
    }
}

pub(super) enum Event {
    Message(String, Value),
    Changed,
    Thumbnails,
    Listing(u64, PathBuf, Result<Vec<Entry>, String>, String),
    /// Provisional rows of a large folder still being read.
    Partial(u64, PathBuf, Vec<Entry>),
    Scanned(u64),
    Preview(u64, Value),
    Transferred(Result<(), String>),
    Stop,
}

pub(super) struct Workers {
    generation: Arc<AtomicU64>,
    scans: Sender<(u64, Vec<PathBuf>)>,
    previews: Sender<(u64, Option<PathBuf>)>,
    transfers: SyncSender<Transfer>,
}

impl Workers {
    pub fn new(events: &Sender<Event>) -> Self {
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        let (scans, rx) = mpsc::channel::<(u64, Vec<PathBuf>)>();
        let tx = events.clone();
        thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                let (id, paths) = rx.try_iter().last().unwrap_or(job);
                let stale = || current.load(Ordering::Relaxed) != id;
                for (i, path) in paths.into_iter().enumerate() {
                    if stale() {
                        break;
                    }
                    let started = std::time::Instant::now();
                    let result = discover(&path, stale, |rows, _| {
                        if !stale() {
                            let _ = tx.send(Event::Partial(id, path.clone(), rows));
                        }
                    })
                    .map(|(rows, stats)| {
                        if std::env::var_os("MOONFRAME_FS_PROFILE").is_some() {
                            eprintln!(
                                "fs-scan {} {} first_ms={:.2} total_ms={:.2}",
                                path.display(),
                                stats.entries,
                                stats.first.as_secs_f64() * 1e3,
                                started.elapsed().as_secs_f64() * 1e3,
                            );
                        }
                        rows
                    })
                    .map_err(|e| e.to_string());
                    if stale() {
                        break;
                    }
                    let free = if i == 0 {
                        available_space_label(&path)
                    } else {
                        String::new()
                    };
                    if tx.send(Event::Listing(id, path, result, free)).is_err() {
                        return;
                    }
                }
                if tx.send(Event::Scanned(id)).is_err() {
                    return;
                }
            }
        });
        let (previews, rx) = mpsc::channel::<(u64, Option<PathBuf>)>();
        let tx = events.clone();
        thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                let (id, path) = rx.try_iter().last().unwrap_or(job);
                if let Some(path) = path
                    && tx.send(Event::Preview(id, read_preview(&path))).is_err()
                {
                    break;
                }
            }
        });
        let (transfers, rx) = mpsc::sync_channel::<Transfer>(32);
        let tx = events.clone();
        thread::spawn(move || {
            for job in rx {
                if tx.send(Event::Transferred(job.run())).is_err() {
                    break;
                }
            }
        });
        Self {
            generation,
            scans,
            previews,
            transfers,
        }
    }

    pub fn scan(&self, paths: Vec<PathBuf>) -> u64 {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.scans.send((id, paths));
        id
    }

    pub fn preview(&self, id: u64, path: Option<PathBuf>) {
        let _ = self.previews.send((id, path));
    }

    pub fn enqueue(&self, job: Transfer) -> Result<(), String> {
        self.transfers
            .try_send(job)
            .map_err(|_| "File transfer queue unavailable or full".to_owned())
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Runtime(Option<Sender<Event>>, pub Option<PathBuf>);

impl Native for Runtime {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.0 = Some(tx.clone());
        let host = host.clone();
        let images = self.1.take();
        thread::Builder::new()
            .name("fs-coordinator".into())
            .spawn(move || {
                let mut provider = Provider::default();
                if let Some(images) = images {
                    provider.viewport.configure(images, tx.clone());
                }
                provider.start(&host, &tx);
                for event in rx {
                    if matches!(event, Event::Stop) {
                        break;
                    }
                    provider.handle(&host, event);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn tick(&mut self, _: &Handle) {}

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        if let Some(tx) = &self.0
            && tx
                .send(Event::Message(from.to_owned(), to_json(&message)))
                .is_err()
        {
            host.fail("filesystem coordinator stopped");
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(Event::Stop);
        }
    }
}
