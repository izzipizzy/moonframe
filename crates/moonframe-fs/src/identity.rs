//! Which file a row stands for. A path can be given to another file and an
//! inode can be reused, so neither alone may carry a selection across listings.
use crate::dir::Entry;
#[cfg(not(windows))]
use std::fs::Metadata;

/// FNV-1a. Stable across launches and releases, which persisted IDs rely on.
fn hash(parts: &[&[u8]]) -> u64 {
    parts
        .iter()
        .flat_map(|part| part.iter().chain(&[0xff]))
        .fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

#[cfg(unix)]
fn linked(meta: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    !meta.is_dir() && meta.nlink() > 1
}
#[cfg(not(any(unix, windows)))]
fn linked(_: &Metadata) -> bool {
    false
}

/// Largest integer a Luau number holds exactly.
const EXACT: u64 = (1 << 53) - 1;

/// From the creation time. 0 without one: the name and inode of a deleted file
/// can both come back for another, so nothing then tells the two apart.
#[cfg(not(windows))]
pub(crate) fn born(meta: &Metadata, name: &str) -> u64 {
    let time = meta
        .created()
        .ok()
        .and_then(|time| time.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_nanos() as u64);
    token(time, linked(meta).then_some(name))
}

#[cfg(windows)]
pub(crate) struct WindowsMeta {
    pub(crate) dir: bool,
    pub(crate) symlink: bool,
    pub(crate) size: u64,
    pub(crate) modified: Option<std::time::SystemTime>,
    pub(crate) id: u64,
    pub(crate) born: u64,
}

#[cfg(any(windows, test))]
fn filetime_to_system_time(ticks: u64) -> Option<std::time::SystemTime> {
    use std::time::{Duration, SystemTime};
    const WINDOWS_UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    const TICKS_PER_SEC: u64 = 10_000_000;
    let duration = |delta: u64| {
        Duration::new(
            delta / TICKS_PER_SEC,
            ((delta % TICKS_PER_SEC) * 100) as u32,
        )
    };
    if ticks >= WINDOWS_UNIX_EPOCH_TICKS {
        SystemTime::UNIX_EPOCH.checked_add(duration(ticks - WINDOWS_UNIX_EPOCH_TICKS))
    } else {
        SystemTime::UNIX_EPOCH.checked_sub(duration(WINDOWS_UNIX_EPOCH_TICKS - ticks))
    }
}

/// Windows directory enumeration omits the file index. Defer opening the
/// entry until the worker's metadata pass, and query the link itself, even
/// for directory junctions. Read identity, attributes, size and timestamps
/// from one `GetFileInformationByHandle` call, only querying `File::metadata`
/// for reparse points to distinguish symlinks from other reparse tags.
#[cfg(windows)]
pub(crate) fn windows_metadata(path: &std::path::Path, name: &str) -> Option<WindowsMeta> {
    use std::{fs::File, os::windows::fs::OpenOptionsExt as _};

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_ATTRIBUTE_DIRECTORY: u64 = 0x0000_0010;
    const FILE_ATTRIBUTE_REPARSE_POINT: u64 = 0x0000_0400;
    let file = File::options()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let info = winapi_util::file::information(&file).ok()?;
    let attrs = info.file_attributes();
    let dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
    let symlink = attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0
        && file
            .metadata()
            .ok()
            .is_some_and(|meta| meta.file_type().is_symlink());
    let index = info.file_index();
    let id = if index == 0 {
        0
    } else {
        hash(&[
            &info.volume_serial_number().to_le_bytes(),
            &index.to_le_bytes(),
        ])
    };
    let linked = !dir && info.number_of_links() > 1;
    let born = token(info.creation_time().unwrap_or(0), linked.then_some(name));
    Some(WindowsMeta {
        dir,
        symlink,
        size: info.file_size(),
        modified: info.last_write_time().and_then(filetime_to_system_time),
        id,
        born,
    })
}

/// Where several names share the file, `name` takes part, so that each row is
/// an object of its own. A rename then loses the identity.
fn token(time: u64, name: Option<&str>) -> u64 {
    if time == 0 {
        return 0;
    }
    let bytes = time.to_le_bytes();
    let token = match name {
        Some(name) => hash(&[&bytes, name.as_bytes()]),
        None => hash(&[&bytes]),
    };
    (token & EXACT) | 1
}

/// A selected row, remembered without keeping its listing alive.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Anchor {
    id: u64,
    born: u64,
}

impl Anchor {
    /// From a row's `id` and `born`. Without `born` it matches no row.
    pub fn new(id: &str, born: Option<u64>) -> Option<Self> {
        let id = u64::from_str_radix(id, 16).ok().filter(|id| *id != 0)?;
        Some(Self {
            id,
            born: born.unwrap_or(0),
        })
    }

    fn matches(&self, entry: &Entry) -> bool {
        self.born != 0 && entry.id == self.id && entry.born == self.born
    }
}

/// `(id, born)` of [`Entry::item`].
#[cfg(all(feature = "desktop", unix))]
pub(crate) fn parse(item: &str) -> Option<(u64, u64)> {
    let (id, born) = item.split_once('-')?;
    Some((
        u64::from_str_radix(id, 16).ok()?,
        u64::from_str_radix(born, 16).ok()?,
    ))
}

pub(crate) fn only(mut found: impl Iterator<Item = usize>) -> Option<usize> {
    let index = found.next()?;
    found.next().is_none().then_some(index)
}

/// The one row that is this object. Two candidates are no answer.
pub(crate) fn locate<'a>(rows: impl Iterator<Item = &'a Entry>, anchor: &Anchor) -> Option<usize> {
    only(
        rows.enumerate()
            .filter(|(_, entry)| anchor.matches(entry))
            .map(|(index, _)| index),
    )
}

impl Entry {
    /// Opaque and the same until the file is replaced. `None` while unknown.
    #[cfg(all(feature = "desktop", unix))]
    pub(crate) fn item(&self) -> Option<String> {
        (self.id != 0 && self.born != 0).then(|| format!("{:016x}-{:016x}", self.id, self.born))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{filetime_to_system_time, token},
        std::time::{Duration, SystemTime},
    };

    #[test]
    fn no_creation_time_is_no_identity() {
        assert_eq!(token(0, None), 0);
        assert_eq!(token(0, Some("linked")), 0);
        assert_ne!(token(1, None), 0);
        assert_ne!(token(1, None), token(2, None));
        assert_ne!(token(1, Some("a")), token(1, Some("b")));
    }

    #[test]
    fn filetime_converts_around_unix_epoch() {
        const EPOCH: u64 = 116_444_736_000_000_000;
        assert_eq!(filetime_to_system_time(EPOCH), Some(SystemTime::UNIX_EPOCH));
        assert_eq!(
            filetime_to_system_time(EPOCH + 10_000_005),
            Some(SystemTime::UNIX_EPOCH + Duration::new(1, 500))
        );
        assert_eq!(
            filetime_to_system_time(EPOCH - 10_000_005),
            SystemTime::UNIX_EPOCH.checked_sub(Duration::new(1, 500))
        );
    }
}
