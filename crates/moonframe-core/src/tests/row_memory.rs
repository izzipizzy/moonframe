//! Live bytes in the inbox owner's Luau state, excluding native nodes and
//! provider storage. Each scenario starts with a new Workspace and VM.
use {
    crate::{
        Data, ListSource, ListWindow, Node, SharedList, Workspace,
        read::MAX_TEXT,
        tests::{app, messaging::messaging_on, write},
    },
    std::{
        fs,
        path::Path,
        sync::{Arc, Weak},
    },
};

const WINDOW: usize = ListWindow::FIRST.len;

#[derive(Debug)]
struct Inbox(Vec<Data>);

impl ListSource for Inbox {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn revision(&self) -> u64 {
        1 // Each publication is a distinct immutable source.
    }

    fn get(&self, index: usize) -> Option<Data> {
        self.0.get(index).cloned()
    }

    fn row_is_lazy(&self, _: usize) -> bool {
        true
    }

    fn field(&self, index: usize, key: &str) -> Option<Data> {
        self.0.get(index)?.get(key).cloned()
    }
}

fn conversation(id: usize, bytes: usize) -> Data {
    // Unique even in the stress case: Luau interns equal strings.
    let preview = format!("{id:0bytes$}");
    assert_eq!(preview.len(), bytes);
    Data::map([
        ("id", Data::from(format!("thread-{id}"))),
        ("name", Data::from("Ana Souza")),
        ("preview", Data::from(preview)),
        ("time", Data::from("9:41")),
        ("unread", Data::Integer(3)),
        ("online", Data::Bool(true)),
    ])
}

fn contains_text(node: &Node, expected: &str) -> bool {
    match node {
        Node::Text(text) => text.text == expected,
        Node::Stack(stack) => stack
            .children
            .iter()
            .any(|node| contains_text(node, expected)),
        _ => false,
    }
}

fn check_view(workspace: &Workspace, inbox: &Inbox) {
    assert!(
        workspace.problems().is_empty(),
        "{:?}",
        workspace.problems()
    );
    let list = workspace.list("messages", "threads");
    if inbox.is_empty() {
        assert!(list.is_none());
        let view = workspace.slot("messages").unwrap().view().unwrap();
        assert!(contains_text(view, "No conversations yet"));
        return;
    }
    let list = list.unwrap();
    assert_eq!(
        (list.start, list.count, list.rows.len()),
        (0, inbox.len(), WINDOW)
    );
    for (row, item) in list.rows.iter().zip(&inbox.0) {
        let preview = item.get("preview").unwrap().as_str().unwrap();
        assert!(contains_text(row, preview));
    }
}

struct Sample {
    phase: &'static str,
    step: usize,
    count: usize,
    before_gc: usize,
    after_gc: usize,
}

fn exercise(reuse: bool, bytes: usize, shift: usize, rounds: usize) -> Vec<Sample> {
    let source = format!(
        r#"
        local list = use "conversation-list"
        return mod {{ view = function(_, app)
            return list {{
                list_id = "threads", reuse_rows = {reuse}, action = "inbox.open",
                conversations = app.items or {{}},
            }}
        end }}
    "#
    );
    let dir = app(&[("messages", &source)]);
    let components = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/components");
    for name in ["avatar", "conversation-list", "count-bubble"] {
        let file = format!("{name}.luau");
        let content = fs::read_to_string(components.join(&file)).unwrap();
        write(dir.path(), &format!("components/{file}"), &content);
    }
    let mut workspace = messaging_on(dir.path());
    // Take the VM handle once, while empty. Drop the raw table before sampling.
    let lua = workspace
        .raw_view("messages")
        .unwrap()
        .unwrap()
        .weak_lua()
        .unwrap()
        .upgrade();
    let mut samples = Vec::new();
    let mut previous = Weak::new();
    let mut publish = |phase, step, items: Vec<Data>| {
        let inbox = Arc::new(Inbox(items));
        let list = SharedList::new(inbox.clone());
        assert!(workspace.set_host("items", Data::VirtualList(list)) > 0);
        check_view(&workspace, &inbox);
        let before_gc = lua.used_memory();
        // Finish any in-progress cycle, then collect again from the new roots.
        lua.gc_collect().unwrap();
        lua.gc_collect().unwrap();
        let after_gc = lua.used_memory();
        assert!(
            previous.upgrade().is_none(),
            "retained old source at {phase} {step}"
        );
        previous = Arc::downgrade(&inbox);
        samples.push(Sample {
            phase,
            step,
            count: inbox.len(),
            before_gc,
            after_gc,
        });
    };
    publish("baseline", 0, Vec::new());
    for step in 0..=rounds {
        // Newest first. Replacement drops the whole old window. A prepend
        // keeps the tail in the source but moves it outside the viewport.
        let end = WINDOW + step * shift;
        let start = if shift == WINDOW {
            end - WINDOW
        } else {
            0
        };
        let items = (start..end)
            .rev()
            .map(|id| conversation(id, bytes))
            .collect();
        publish(
            if step == 0 {
                "initial"
            } else {
                "update"
            },
            step,
            items,
        );
    }
    publish("empty", rounds + 1, Vec::new());
    samples
}

#[test]
fn old_inboxes_are_released_and_large_previews_stop_accumulating() {
    for reuse in [false, true] {
        for shift in [WINDOW, 2] {
            let samples = exercise(reuse, MAX_TEXT, shift, 5);
            // Compare against the second full window, when both generations
            // have filled. Allow allocator variation but not another window
            // of unique previews, even after the list disappears.
            let filled = samples[2].after_gc;
            for sample in &samples[3..] {
                assert!(sample.after_gc < filled + WINDOW * MAX_TEXT);
            }
        }
    }
}

#[test]
#[ignore = "Luau heap measurement, run in release with --ignored --nocapture"]
fn measure_row_memory() {
    println!(
        "\nROW_MEMORY,reuse_rows,preview_bytes,shift,phase,step,count,before_gc_bytes,after_gc_bytes"
    );
    for bytes in [80, MAX_TEXT] {
        for shift in [WINDOW, 2] {
            for reuse in [false, true] {
                for sample in exercise(reuse, bytes, shift, 32) {
                    let Sample {
                        phase,
                        step,
                        count,
                        before_gc,
                        after_gc,
                    } = sample;
                    println!(
                        "ROW_MEMORY,{reuse},{bytes},{shift},{phase},{step},{count},{before_gc},{after_gc}"
                    );
                }
            }
        }
    }
}

#[test]
fn empty_inbox_drops_large_previews_after_collection() {
    let samples = exercise(true, MAX_TEXT, 2, 4);
    let initial = samples[0].after_gc;
    let empty = samples.last().unwrap().after_gc;
    // Leave headroom for pages retained by the VM, but less than half
    // a single window of distinct maximum-size preview strings.
    assert!(
        empty < initial + WINDOW * MAX_TEXT / 2,
        "{initial} -> {empty}"
    );
}
