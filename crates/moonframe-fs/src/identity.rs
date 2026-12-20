//! Which file a row stands for. A path can be given to another file and an
//! inode can be reused, so neither alone may carry a selection across listings.
use {
    crate::dir::Entry,
    std::{fs::Metadata, path::Path, time::SystemTime},
};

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
#[cfg(not(unix))]
fn linked(_: &Metadata) -> bool {
    false
}

/// Largest integer a Luau number holds exactly.
const EXACT: u64 = (1 << 53) - 1;

/// From the creation time, never 0. Without one, or where several names share the
/// file, the name takes part: a rename then loses the identity instead of
/// risking a wrong match.
pub(crate) fn born(meta: &Metadata, name: &str) -> u64 {
    let time = meta
        .created()
        .ok()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_nanos() as u64);
    let bytes = time.to_le_bytes();
    let token = if time == 0 || linked(meta) {
        hash(&[&bytes, name.as_bytes()])
    } else {
        hash(&[&bytes])
    };
    (token & EXACT) | 1
}

/// A selected row, remembered without keeping its listing alive.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Anchor {
    id: u64,
    born: u64,
    path: String,
}

impl Anchor {
    /// From a row's `id`, `born` (absent while provisional) and `path`.
    pub fn new(id: &str, born: Option<u64>, path: &str) -> Option<Self> {
        let id = u64::from_str_radix(id, 16).ok().filter(|id| *id != 0)?;
        Some(Self {
            id,
            born: born.unwrap_or(0),
            path: path.to_owned(),
        })
    }

    fn matches(&self, entry: &Entry) -> bool {
        entry.id == self.id
            && if self.born == 0 || entry.born == 0 {
                Path::new(&entry.path) == Path::new(&self.path)
            } else {
                entry.born == self.born
            }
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
