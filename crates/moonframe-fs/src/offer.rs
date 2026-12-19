//! Capture an authorized, immutable listing row on dispatch. Disk access
//! occurs only when the worker consumes the offer. No caller-supplied paths.
use {
    moonframe_core::{Data, Workspace},
    rustix::fs::{Mode, OFlags, open, openat},
    std::{
        fs::{File, Metadata},
        io::Read,
        os::unix::fs::MetadataExt,
        path::{Component, Path, PathBuf},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Denied,
    Stale,
    Unsupported,
    TooLarge,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stamp([u64; 7]);
impl Stamp {
    pub(crate) fn new(m: &Metadata) -> Self {
        Self([
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime() as u64,
            m.mtime_nsec() as u64,
            m.ctime() as u64,
            m.ctime_nsec() as u64,
        ])
    }

    pub(crate) fn version(&self) -> String {
        format!("{:x?}", self.0)
    }
}

/// This short-lived handle stays in native host code.
pub struct WavOffer {
    path: PathBuf,
    version: String,
    revision: u64,
}

impl WavOffer {
    pub fn selected(ws: &Workspace, owner: &str, ticket: &str) -> Result<Self, Error> {
        let fs = ws.host_value("fs").ok_or(Error::Denied)?;
        if fs.get("file_exchange").and_then(Data::as_str) != Some(owner) {
            return Err(Error::Denied);
        }
        let slot = ws.slot(owner).ok_or(Error::Denied)?;
        let field = |name| slot.state_field(name).ok_or(Error::Stale);
        let Some(index) = field("index")?
            .as_i64()
            .and_then(|n| usize::try_from(n).ok())
        else {
            return Err(Error::Stale);
        };
        let revision = field("revision")?
            .as_i64()
            .and_then(|n| u64::try_from(n).ok())
            .ok_or(Error::Stale)?;
        let selected = field("selected")?;
        let selected = selected.as_str().ok_or(Error::Stale)?;
        let Data::Map(group) = field("selection")? else {
            return Err(Error::Stale);
        };
        if group.len() != 1 || group.get(selected).and_then(Data::as_bool) != Some(false) {
            return Err(Error::Denied);
        }
        let dir = fs.get("path").and_then(Data::as_str).ok_or(Error::Stale)?;
        if field("current")?.as_str() != Some(dir) {
            return Err(Error::Stale);
        }
        let listing = fs
            .get("directories")
            .and_then(|d| d.get(dir))
            .ok_or(Error::Stale)?;
        Self::capture(listing, dir, selected, revision, index, ticket)
    }

    fn capture(
        listing: &Data,
        dir: &str,
        selected: &str,
        revision: u64,
        index: usize,
        ticket: &str,
    ) -> Result<Self, Error> {
        let Some(Data::VirtualList(rows)) = listing.get("entries") else {
            return Err(Error::Stale);
        };
        if rows.revision() != revision
            || listing.get("partial").and_then(Data::as_bool) != Some(false)
        {
            return Err(Error::Stale);
        }
        let pos = index.checked_sub(1).ok_or(Error::Stale)?;
        let row = rows.get(pos).ok_or(Error::Stale)?;
        let id = row.get("id").and_then(Data::as_str).ok_or(Error::Stale)?;
        let path = PathBuf::from(selected);
        if ticket != format!("{revision}.{index}.{id}")
            || row.get("path").and_then(Data::as_str) != Some(selected)
            || !path.is_absolute()
            || path.parent() != Some(Path::new(dir))
        {
            return Err(Error::Stale);
        }
        let Some(Data::String(version)) = rows.field(pos, "wav_revision") else {
            return Err(Error::Unsupported);
        };
        Ok(Self {
            path,
            version,
            revision,
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn verified(&self) -> Result<(File, u64), Error> {
        let flags = OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::NONBLOCK;
        let directory = flags | OFlags::DIRECTORY;
        let mut fd = open("/", directory, Mode::empty()).map_err(|_| Error::Stale)?;
        let mut parts = self.path.components();
        if parts.next() != Some(Component::RootDir) {
            return Err(Error::Denied);
        }
        let mut parts = parts.peekable();
        while let Some(part) = parts.next() {
            let Component::Normal(name) = part else {
                return Err(Error::Denied);
            };
            let mode = if parts.peek().is_some() {
                directory
            } else {
                flags
            };
            fd = openat(&fd, name, mode, Mode::empty()).map_err(|_| Error::Stale)?;
        }
        let file = File::from(fd);
        let meta = file.metadata().map_err(|_| Error::Stale)?;
        if !meta.is_file() || Stamp::new(&meta).version() != self.version {
            return Err(Error::Stale);
        }
        Ok((file, meta.len()))
    }

    /// Consume once on a worker. Re-open the name at the end to detect renames.
    pub fn snapshot(
        self,
        limit: usize,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Vec<u8>, Error> {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let (mut file, len) = self.verified()?;
        let size = usize::try_from(len).map_err(|_| Error::TooLarge)?;
        if size > limit {
            return Err(Error::TooLarge);
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Error::TooLarge)?;
        let mut buf = [0; 32 * 1024];
        while bytes.len() < size {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let n = buf.len().min(size - bytes.len());
            file.read_exact(&mut buf[..n]).map_err(|_| Error::Stale)?;
            bytes.extend_from_slice(&buf[..n]);
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        self.verified()?;
        Ok(bytes)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        super::*,
        crate::{
            dir::scan,
            listing::{Cache, Options},
        },
        std::{fs, os::unix::fs::symlink},
    };

    #[test]
    fn one_revision_one_regular_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.to_str().unwrap();
        let file = root.join("Pacific.WAV");
        let name = file.to_str().unwrap();
        fs::write(&file, vec![3; 66000]).unwrap();
        let mut cache = Cache::default();
        cache.store(root.clone(), Ok(scan(&root, || false).unwrap()));
        let listing = cache.view(&root, &Options::default()).unwrap();
        let Some(Data::VirtualList(rows)) = listing.get("entries") else {
            panic!()
        };
        let rev = rows.revision();
        let row = rows.get(0).unwrap();
        let ticket = format!("{rev}.1.{}", row.get("id").unwrap().as_str().unwrap());
        let capture = || WavOffer::capture(&listing, dir, name, rev, 1, &ticket).unwrap();
        assert!(WavOffer::capture(&listing, dir, name, rev + 1, 1, &ticket).is_err());
        assert!(WavOffer::capture(&listing, dir, name, rev, 1, "wrong").is_err());
        assert_eq!(capture().snapshot(100, || false), Err(Error::TooLarge));
        let mut calls = 0;
        assert_eq!(
            capture().snapshot(66000, || {
                calls += 1;
                calls == 3
            }),
            Err(Error::Cancelled)
        );
        let bytes = capture().snapshot(66000, || false).unwrap();
        let pending = capture();
        let moved = root.join("old.wav");
        fs::rename(&file, &moved).unwrap();
        fs::write(&file, vec![4; 66000]).unwrap();
        assert_eq!(pending.snapshot(66000, || false), Err(Error::Stale));
        fs::remove_file(&file).unwrap();
        symlink(moved, &file).unwrap();
        assert_eq!(capture().snapshot(66000, || false), Err(Error::Stale));
        assert_eq!(bytes, vec![3; 66000]);
    }
}
