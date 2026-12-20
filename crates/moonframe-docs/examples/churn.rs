//! churn [--reuse] [--samples N]
//!
//! Each scenario starts with two empty inboxes. Time only the accepted
//! set_host_input calls, including the first pair after opening. Update
//! sample zero warms the window. No anchor refill or host rendering.
use {
    moonframe_core::{
        Action, Data, ListSource, ListWindow, Node, SharedList, Workspace, perf::ProviderRevision,
    },
    std::{
        env, fs,
        io::{self, Write},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::{Duration, Instant},
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const WINDOW: usize = ListWindow::FIRST.len;
const OWNER: &str = r#"
local conversations = use "conversation-list"
return mod {
    view = function(_, app)
        local input = app.TOPIC or {}
        return conversations {
            list_id = "threads", reuse_rows = REUSE, conversations = input.items or {},
            selected = input.selected, action = input.action, event = input.event, to = input.to,
        }
    end,
}"#;

fn open(reuse: bool) -> Result<(tempfile::TempDir, Workspace)> {
    let dir = tempfile::tempdir()?;
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod { view = function() return ui.row { ui.mount "left", ui.mount "right" } end }"#,
    )?;
    for name in ["left", "right"] {
        let folder = dir.path().join("mods").join(name);
        fs::create_dir_all(&folder)?;
        let source = OWNER
            .replace("TOPIC", name)
            .replace("REUSE", &reuse.to_string());
        fs::write(folder.join("main.luau"), source)?;
    }
    let components = dir.path().join("components");
    fs::create_dir(&components)?;
    for (name, source) in [
        (
            "avatar",
            include_str!("../../../app/components/avatar.luau"),
        ),
        (
            "conversation-list",
            include_str!("../../../app/components/conversation-list.luau"),
        ),
        (
            "count-bubble",
            include_str!("../../../app/components/count-bubble.luau"),
        ),
    ] {
        fs::write(components.join(format!("{name}.luau")), source)?;
    }
    let ws = Workspace::open_for_window(
        dir.path(),
        false,
        None,
        [("messaging".to_owned(), true)].into(),
    );
    Ok((dir, ws))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Prepend,
    Replace,
    Partial,
    Edit,
    Selection,
    Click,
}

// The offscreen half makes an accidental full traversal observable.
struct Inbox {
    owner: &'static str,
    items: Arc<[Data]>,
    selected: String,
    action: &'static str,
    event: &'static str,
    to: &'static str,
}

impl Inbox {
    fn new(owner: &'static str, scenario: Scenario, step: u32) -> Self {
        let inserted = match scenario {
            Scenario::Prepend => {
                i64::from(step)
                    * if owner == "left" {
                        1
                    } else {
                        2
                    }
            },
            _ => 0,
        };
        let alternate = step % 2 == 1;
        let reroute = scenario == Scenario::Click && alternate;
        let generation = if scenario == Scenario::Replace {
            step
        } else {
            0
        };
        let id = |number: i64| format!("{owner}/{generation}/{number}");
        let items = (0..128 + inserted)
            .map(|index| {
                let number = index - inserted;
                let edited = alternate
                    && (matches!(scenario, Scenario::Edit | Scenario::Replace)
                        || (scenario == Scenario::Partial && index % 4 == 0));
                Data::map([
                    ("id", Data::from(id(number))),
                    ("name", Data::from(format!("Contact {number}"))),
                    (
                        "preview",
                        Data::from(if edited {
                            "Version B"
                        } else {
                            "Version A"
                        }),
                    ),
                    ("unread", Data::Integer(2)),
                ])
            })
            .collect();
        Self {
            owner,
            items,
            // On prepend the selection follows the original conversation,
            // even once it leaves the window.
            selected: id(if scenario == Scenario::Selection && alternate {
                63
            } else {
                0
            }),
            action: if reroute {
                "inbox.show"
            } else {
                "inbox.open"
            },
            event: if reroute {
                "show"
            } else {
                "pick"
            },
            to: if reroute {
                "right"
            } else {
                "left"
            },
        }
    }

    fn input(&self) -> Install {
        let source = Arc::new(Threads {
            items: self.items.clone(),
            reads: std::array::from_fn(|_| AtomicUsize::new(0)),
            outside: AtomicUsize::new(0),
        });
        let data = Data::map([
            ("items", Data::VirtualList(SharedList::new(source.clone()))),
            ("selected", Data::from(self.selected.clone())),
            ("event", Data::from(self.event)),
            ("action", Data::from(self.action)),
            ("to", Data::from(self.to)),
        ]);
        Install {
            owner: self.owner,
            data,
            source,
        }
    }
}

#[derive(Debug)]
struct Threads {
    items: Arc<[Data]>,
    reads: [AtomicUsize; WINDOW],
    outside: AtomicUsize,
}

impl ListSource for Threads {
    fn len(&self) -> usize {
        self.items.len()
    }

    // Deliberately collide across distinct immutable provider snapshots.
    fn revision(&self) -> u64 {
        1
    }

    fn get(&self, index: usize) -> Option<Data> {
        self.reads
            .get(index)
            .unwrap_or(&self.outside)
            .fetch_add(1, Ordering::Relaxed);
        self.items.get(index).cloned()
    }
}

struct Install {
    owner: &'static str,
    data: Data,
    source: Arc<Threads>,
}

impl Install {
    fn apply(self, ws: &mut Workspace, stamp: ProviderRevision) -> Result<(Duration, usize)> {
        let input = Some(stamp.into());
        let start = Instant::now();
        let draws = ws.set_host_input(self.owner, self.data, input);
        let elapsed = start.elapsed();
        if draws != 1 || ws.host_revision(self.owner) != Some(stamp) || !ws.problems().is_empty() {
            return Err(format!("{}: {draws} draws, {:?}", self.owner, ws.problems()).into());
        }
        let reads = self
            .source
            .reads
            .each_ref()
            .map(|count| count.load(Ordering::Relaxed));
        if reads != [1; WINDOW] || self.source.outside.load(Ordering::Relaxed) != 0 {
            return Err(format!(
                "{}: unexpected reads {reads:?}, outside {:?}",
                self.owner, self.source.outside
            )
            .into());
        }
        Ok((elapsed, reads.iter().sum()))
    }
}

// FNV-1a over observed identities, click routing, selection and displayed
// text. Full typed node equality below also checks styles and child slots.
struct Fingerprint(u64);

impl Fingerprint {
    fn add(&mut self, value: &str) {
        for byte in value.bytes().chain([0]) {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }

    fn text(&mut self, node: &Node, preview: &str) -> bool {
        match node {
            Node::Text(text) => {
                self.add(&text.text);
                text.text == preview
            },
            Node::Stack(stack) => {
                let mut found = false;
                for child in &stack.children {
                    found |= self.text(child, preview);
                }
                found
            },
            _ => false,
        }
    }
}

fn check(
    ws: &Workspace,
    fresh: &Workspace,
    inbox: &Inbox,
    hash: &mut Fingerprint,
) -> Result<usize> {
    let owner = inbox.owner;
    let list = ws.list(owner, "threads").ok_or("missing list")?;
    let reference = fresh.list(owner, "threads").ok_or("missing reference")?;
    if list.start != 0
        || list.count != inbox.items.len()
        || list.rows.len() != WINDOW
        || list != reference
    {
        return Err(format!("{owner}: wrong window or mismatch with fresh list").into());
    }
    for (index, (node, item)) in list.rows.iter().zip(inbox.items.iter()).enumerate() {
        let Node::Stack(row) = node else {
            return Err("expected conversation row".into());
        };
        let target = node.semantic_action().ok_or("missing semantic click")?;
        let Some(Action::Send { to: Some(to), msg }) = &row.action else {
            return Err("missing click message".into());
        };
        let preview = item
            .get("preview")
            .and_then(Data::as_str)
            .ok_or("missing preview")?;
        if item.get("id").and_then(Data::as_str) != Some(&target.id)
            || target.action != inbox.action
            || to != inbox.to
            || msg.get(inbox.event) != item.get("id")
            || row.selected != (target.id == inbox.selected)
            || !hash.text(node, preview)
        {
            return Err(format!("{owner}: stale content or click at {index}").into());
        }
        hash.add(&target.id);
        hash.add(&target.action);
        hash.add(to);
        hash.add(inbox.event);
        hash.add(if row.selected {
            "selected"
        } else {
            ""
        });
    }
    Ok(list.rows.len())
}

fn replay(out: &mut impl Write, reuse: bool, samples: u32) -> Result<()> {
    writeln!(
        out,
        "scenario,stage,sample,reuse,left_ns,right_ns,ns,left_reads,right_reads,rows,fingerprint"
    )?;
    for scenario in [
        Scenario::Prepend,
        Scenario::Replace,
        Scenario::Partial,
        Scenario::Edit,
        Scenario::Selection,
        Scenario::Click,
    ] {
        let (_dir, mut ws) = open(reuse)?;
        let (_reference_dir, mut fresh) = open(false)?;
        let name = format!("{scenario:?}").to_lowercase();
        for step in 0..=samples.checked_add(1).ok_or("too many samples")? {
            let left = Inbox::new("left", scenario, step);
            let right = Inbox::new("right", scenario, step);
            let request = u64::from(step) + 1;
            let stamp = ProviderRevision {
                request,
                generation: request,
            };
            let (a, b) = (left.input(), right.input());
            let (l, left_reads) = a.apply(&mut ws, stamp)?;
            let (r, right_reads) = b.apply(&mut ws, stamp)?;
            left.input().apply(&mut fresh, stamp)?;
            right.input().apply(&mut fresh, stamp)?;
            let mut hash = Fingerprint(0xcbf29ce484222325);
            let rows =
                check(&ws, &fresh, &left, &mut hash)? + check(&ws, &fresh, &right, &mut hash)?;
            let (stage, sample) = match step {
                0 => ("initial", 0),
                _ => ("update", step - 1),
            };
            writeln!(
                out,
                "{name},{stage},{sample},{reuse},{},{},{},{left_reads},{right_reads},{rows},{:016x}",
                l.as_nanos(),
                r.as_nanos(),
                (l + r).as_nanos(),
                hash.0
            )?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let mut reuse = false;
    let mut samples = 30;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--reuse" => reuse = true,
            "--samples" => samples = args.next().ok_or("missing sample count")?.parse()?,
            _ => return Err("usage: churn [--reuse] [--samples N]".into()),
        }
    }
    replay(&mut io::stdout().lock(), reuse, samples)
}

#[cfg(test)]
mod tests {
    use crate::{Inbox, Result, Scenario, WINDOW, replay};

    #[test]
    fn churn_preserves_exactly_the_intended_rows() {
        for (owner, shift) in [("left", 1), ("right", 2)] {
            for step in 1..=3 {
                let before = Inbox::new(owner, Scenario::Prepend, step - 1);
                let after = Inbox::new(owner, Scenario::Prepend, step);
                assert_eq!(after.items.len(), before.items.len() + shift);
                assert_eq!(&after.items[shift..], &*before.items);
                assert_eq!(before.selected, after.selected);
            }
        }
        for (scenario, edits) in [
            (Scenario::Partial, WINDOW / 4),
            (Scenario::Edit, WINDOW),
            (Scenario::Selection, 0),
            (Scenario::Click, 0),
        ] {
            let a = Inbox::new("left", scenario, 0);
            let b = Inbox::new("left", scenario, 1);
            assert_eq!(a.items.len(), b.items.len());
            let mut changed = 0;
            for (old, new) in a.items.iter().zip(b.items.iter()).take(WINDOW) {
                assert_eq!(old.get("id"), new.get("id"));
                changed += usize::from(old != new);
            }
            assert_eq!(changed, edits);
            assert_eq!(a.selected != b.selected, scenario == Scenario::Selection);
            assert_eq!(a.to != b.to, scenario == Scenario::Click);
        }
        let a = Inbox::new("right", Scenario::Replace, 1);
        let b = Inbox::new("right", Scenario::Replace, 2);
        assert_eq!(a.items.len(), b.items.len());
        for item in &*a.items {
            assert!(b.items.iter().all(|next| next.get("id") != item.get("id")));
        }
    }

    fn fingerprints(reuse: bool) -> Result<Vec<String>> {
        let mut csv = Vec::new();
        replay(&mut csv, reuse, 1)?;
        let csv = String::from_utf8(csv)?;
        let mut lines = csv.lines().skip(1);
        let mut hashes = Vec::new();
        for scenario in [
            "prepend",
            "replace",
            "partial",
            "edit",
            "selection",
            "click",
        ] {
            for (stage, sample) in [("initial", "0"), ("update", "0"), ("update", "1")] {
                let fields: Vec<_> = lines.next().unwrap().split(',').collect();
                assert_eq!(&fields[..3], &[scenario, stage, sample]);
                assert_eq!(fields[3], reuse.to_string());
                assert_eq!(
                    fields[4].parse::<u128>()? + fields[5].parse::<u128>()?,
                    fields[6].parse::<u128>()?
                );
                assert_eq!(&fields[7..10], &["64", "64", "128"]);
                let hash = fields[10].to_owned();
                if stage == "update" {
                    assert_ne!(hashes.last(), Some(&hash), "{scenario} did not change");
                }
                hashes.push(hash);
            }
        }
        assert!(lines.next().is_none());
        Ok(hashes)
    }

    #[test]
    fn both_modes_agree() -> Result<()> {
        assert_eq!(fingerprints(false)?, fingerprints(true)?);
        Ok(())
    }
}
