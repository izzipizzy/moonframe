//! Shallow top-level state key diffing for opt-in `trace_view` sessions.
//!
//! Stores ONLY top-level key names and 128-bit value fingerprints — NEVER
//! state values — and runs ONLY when `slot.history.is_some()`.

use {
    crate::Data,
    std::{
        collections::{BTreeMap, hash_map::DefaultHasher},
        hash::{Hash, Hasher},
    },
};

/// Maximum top-level state keys tracked per traced slot.
const MAX_STATE_KEYS: usize = 256;
/// Maximum distinct changed state keys accumulated in summary counters.
const MAX_CHANGED_KEY_COUNTERS: usize = 64;
/// Maximum changed keys reported for the most recent update.
const MAX_LAST_CHANGED: usize = 32;
/// Maximum key name length retained.
const MAX_KEY_BYTES: usize = 256;
/// Per-snapshot node visit budget so huge nested state stays bounded.
const MAX_HASH_NODES: usize = 4_096;

type Fingerprint = (u64, u64);

#[derive(Clone, Debug, PartialEq, Eq)]
enum StateSnapshot {
    Unseeded,
    Map {
        keys: BTreeMap<String, Fingerprint>,
        overflow: bool,
        overflow_hash: Fingerprint,
    },
    Scalar(Fingerprint),
}

/// Bounded top-level state-key change tracker for one traced slot.
#[derive(Clone, Debug)]
pub(super) struct StateDiffTracker {
    snapshot: StateSnapshot,
    /// Cumulative number of update observations where each top-level key changed.
    key_counts: BTreeMap<String, u64>,
    /// Number of changed-key occurrences dropped after `MAX_CHANGED_KEY_COUNTERS` was reached.
    overflow_changes: u64,
    /// Top-level key names changed in the most recent observed state transition.
    last_changed: Vec<String>,
    /// Total count of changed keys in the most recent observed transition (including any omitted).
    last_changed_count: usize,
    /// Total count of non-empty state transitions observed.
    state_changing_batches: u64,
}

impl Default for StateDiffTracker {
    fn default() -> Self {
        Self {
            snapshot: StateSnapshot::Unseeded,
            key_counts: BTreeMap::new(),
            overflow_changes: 0,
            last_changed: Vec::new(),
            last_changed_count: 0,
            state_changing_batches: 0,
        }
    }
}

impl StateDiffTracker {
    /// Capture an initial baseline fingerprint without counting it as a diff.
    pub(super) fn seed(&mut self, state: &Data) {
        self.snapshot = capture_snapshot(state);
    }

    /// Compare `state` against the last captured fingerprint and update
    /// bounded changed-key counters. Returns `true` if any top-level key
    /// (or root scalar value) changed.
    pub(super) fn observe(&mut self, state: &Data) -> bool {
        let next = capture_snapshot(state);
        if matches!(self.snapshot, StateSnapshot::Unseeded) {
            self.snapshot = next;
            return false;
        }
        let (changed, total_changed) = diff_snapshots(&self.snapshot, &next);
        self.snapshot = next;

        if total_changed == 0 {
            self.last_changed.clear();
            self.last_changed_count = 0;
            return false;
        }

        self.state_changing_batches += 1;
        self.last_changed_count = total_changed;
        self.last_changed = changed.iter().take(MAX_LAST_CHANGED).cloned().collect();
        for key in changed {
            if let Some(count) = self.key_counts.get_mut(&key) {
                *count += 1;
            } else if self.key_counts.len() < MAX_CHANGED_KEY_COUNTERS {
                self.key_counts.insert(key, 1);
            } else {
                self.overflow_changes += 1;
            }
        }
        true
    }

    /// Top changed top-level state key names (sorted by count descending, then
    /// key name ascending). Callers must redact when `include_private == false`.
    pub(super) fn top_changed_keys(&self, limit: usize) -> Vec<(String, u64)> {
        let mut entries: Vec<(String, u64)> = self
            .key_counts
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        entries.truncate(limit);
        entries
    }

    pub(super) fn last_changed_keys(&self) -> &[String] {
        &self.last_changed
    }

    pub(super) fn last_changed_count(&self) -> usize {
        self.last_changed_count
    }

    pub(super) fn distinct_changed_key_count(&self) -> usize {
        self.key_counts.len() + usize::from(self.overflow_changes > 0)
    }

    pub(super) fn has_state_changes(&self) -> bool {
        self.state_changing_batches > 0
    }
}

fn capture_snapshot(state: &Data) -> StateSnapshot {
    let mut budget = MAX_HASH_NODES;
    match state {
        Data::Map(entries) => {
            let mut keys = BTreeMap::new();
            let mut overflow = false;
            let mut ov_a = DefaultHasher::new();
            let mut ov_b = DefaultHasher::new();
            0x9e37_79b9_7f4a_7c15_u64.hash(&mut ov_b);
            for (idx, (key, val)) in entries.iter().enumerate() {
                if idx < MAX_STATE_KEYS && key.len() <= MAX_KEY_BYTES {
                    let fp = fingerprint_data(val, &mut budget);
                    keys.insert(key.clone(), fp);
                } else {
                    overflow = true;
                    key.hash(&mut ov_a);
                    key.hash(&mut ov_b);
                    let fp = fingerprint_data(val, &mut budget);
                    fp.hash(&mut ov_a);
                    fp.hash(&mut ov_b);
                }
            }
            StateSnapshot::Map {
                keys,
                overflow,
                overflow_hash: (ov_a.finish(), ov_b.finish()),
            }
        },
        other => StateSnapshot::Scalar(fingerprint_data(other, &mut budget)),
    }
}

fn diff_snapshots(prev: &StateSnapshot, next: &StateSnapshot) -> (Vec<String>, usize) {
    match (prev, next) {
        (
            StateSnapshot::Map {
                keys: prev_keys,
                overflow: prev_ov,
                overflow_hash: prev_ov_h,
            },
            StateSnapshot::Map {
                keys: next_keys,
                overflow: next_ov,
                overflow_hash: next_ov_h,
            },
        ) => {
            let mut changed = Vec::new();
            for (key, next_fp) in next_keys {
                if prev_keys.get(key) != Some(next_fp) {
                    changed.push(key.clone());
                }
            }
            for key in prev_keys.keys() {
                if !next_keys.contains_key(key) {
                    changed.push(key.clone());
                }
            }
            changed.sort();
            let mut total = changed.len();
            if (*prev_ov || *next_ov) && (prev_ov != next_ov || prev_ov_h != next_ov_h) {
                total += 1;
            }
            (changed, total)
        },
        (StateSnapshot::Scalar(a), StateSnapshot::Scalar(b)) => {
            if a == b {
                (Vec::new(), 0)
            } else {
                (vec!["<root>".to_owned()], 1)
            }
        },
        (_, StateSnapshot::Map { keys, .. }) => {
            let changed: Vec<String> = keys.keys().cloned().collect();
            let total = changed.len().max(1);
            (changed, total)
        },
        (StateSnapshot::Map { keys, .. }, _) => {
            let changed: Vec<String> = keys.keys().cloned().collect();
            let total = changed.len().max(1);
            (changed, total)
        },
        (StateSnapshot::Unseeded, _) | (_, StateSnapshot::Unseeded) => (Vec::new(), 0),
    }
}

fn fingerprint_data(data: &Data, budget: &mut usize) -> Fingerprint {
    let mut a = DefaultHasher::new();
    let mut b = DefaultHasher::new();
    0x517c_c1b7_2722_0a95_u64.hash(&mut b);
    hash_data(data, &mut a, &mut b, budget);
    (a.finish(), b.finish())
}

fn hash_data(data: &Data, a: &mut DefaultHasher, b: &mut DefaultHasher, budget: &mut usize) {
    if *budget == 0 {
        0xff_u8.hash(a);
        0xfe_u8.hash(b);
        return;
    }
    *budget -= 1;
    match data {
        Data::Nil => {
            0_u8.hash(a);
            0_u8.hash(b);
        },
        Data::Bool(v) => {
            1_u8.hash(a);
            1_u8.hash(b);
            v.hash(a);
            v.hash(b);
        },
        Data::Integer(v) => {
            2_u8.hash(a);
            2_u8.hash(b);
            v.hash(a);
            v.hash(b);
        },
        Data::Number(v) => {
            3_u8.hash(a);
            3_u8.hash(b);
            let bits = if *v == 0.0 {
                0.0_f64.to_bits()
            } else {
                v.to_bits()
            };
            bits.hash(a);
            bits.hash(b);
        },
        Data::String(s) => {
            4_u8.hash(a);
            4_u8.hash(b);
            s.len().hash(a);
            s.hash(a);
            s.hash(b);
        },
        Data::List(items) => {
            5_u8.hash(a);
            5_u8.hash(b);
            items.len().hash(a);
            items.len().hash(b);
            for item in items {
                if *budget == 0 {
                    break;
                }
                hash_data(item, a, b, budget);
            }
        },
        Data::Map(entries) => {
            6_u8.hash(a);
            6_u8.hash(b);
            entries.len().hash(a);
            entries.len().hash(b);
            for (k, v) in entries {
                if *budget == 0 {
                    break;
                }
                k.hash(a);
                k.hash(b);
                hash_data(v, a, b, budget);
            }
        },
        Data::VirtualList(list) => {
            7_u8.hash(a);
            7_u8.hash(b);
            list.len().hash(a);
            list.len().hash(b);
            list.revision().hash(a);
            list.revision().hash(b);
        },
    }
}
