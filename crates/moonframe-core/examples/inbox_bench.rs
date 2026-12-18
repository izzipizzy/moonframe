//! Exercise the real conversation-list component from a native virtual topic.
//! cargo run --release -p moonframe-core --example inbox_bench > inbox.csv
use {
    moonframe_core::{AppLayer, Data, ListSource, ListWindow, Roots, SharedList, Workspace},
    std::{
        fs,
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Instant,
    },
};

#[derive(Debug)]
struct Inbox {
    count: usize,
    shift: usize,
    reads: AtomicUsize,
}

impl ListSource for Inbox {
    fn len(&self) -> usize {
        self.count
    }

    fn revision(&self) -> u64 {
        0
    }

    fn get(&self, index: usize) -> Option<Data> {
        if index >= self.count {
            return None;
        }
        self.reads.fetch_add(1, Ordering::Relaxed);
        let id = (index + self.shift) % self.count;
        Some(Data::map([
            ("id", Data::String(format!("thread/{id}"))),
            ("name", Data::String(format!("Contact {id}"))),
            ("preview", Data::from("See you at the station")),
            ("time", Data::from("9:41")),
            ("online", Data::Bool(id.is_multiple_of(3))),
            (
                "unread",
                Data::Integer(if id.is_multiple_of(4) {
                    2
                } else {
                    0
                }),
            ),
        ]))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    fs::create_dir_all(dir.path().join("mods/inbox"))?;
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod { view=function() return ui.mount "inbox" end }"#,
    )?;
    fs::write(
        dir.path().join("mods/inbox/main.luau"),
        r#"
        local conversations = use "conversation-list"
        return mod {
            view=function(_,app)
                return conversations {
                    conversations=app.items or {}, list_id=if app.windowed then "threads" else nil,
                    action="inbox.open", selected="thread/1"
                }
            end
        }"#,
    )?;
    let roots = Roots::bundled(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        vec![],
        AppLayer {
            path: dir.path().to_owned(),
            keep: vec![],
        },
    );
    let mut ws =
        Workspace::open_for_window(roots, false, None, [("messaging".to_owned(), true)].into());
    println!("mode,count,sample,publish_us,rows_read,tail_us,tail_reads");
    for (windowed, count) in [(false, 200), (true, 200), (true, 10000), (true, 100000)] {
        ws.set_host("items", Data::List(vec![]));
        ws.set_host("windowed", Data::Bool(windowed));
        for sample in 0..=30 {
            let source = Arc::new(Inbox {
                count,
                shift: sample % 2,
                reads: AtomicUsize::new(0),
            });
            let topic = SharedList::new(source.clone()).into();
            let start = Instant::now();
            let ran = ws.set_host("items", topic);
            let elapsed = start.elapsed().as_micros();
            let reads = source.reads.swap(0, Ordering::Relaxed);
            if ran == 0 || !ws.problems().is_empty() {
                return Err(format!("publish failed: {:?}", ws.problems()).into());
            }
            let mode = if windowed {
                "list"
            } else {
                "column"
            };
            let expected = if windowed {
                ListWindow::FIRST.len
            } else {
                count
            };
            if reads != expected {
                return Err(format!("{mode} read {reads} rows, expected {expected}").into());
            }
            let tree = ws.view_tree("inbox", &|_| true, &|_, _| None)?;
            if !tree
                .nodes
                .iter()
                .any(|n| n.selected && n.semantic.as_ref().is_some_and(|a| a.id == "thread/1"))
            {
                return Err("missing selected conversation".into());
            }
            let mut tail = String::new();
            let mut fetched = String::new();
            if windowed {
                let window = ListWindow {
                    start: count - ListWindow::FIRST.len,
                    ..ListWindow::FIRST
                };
                let start = Instant::now();
                ws.set_list_window("inbox", "threads", window);
                tail = start.elapsed().as_micros().to_string();
                let tail_reads = source.reads.load(Ordering::Relaxed);
                if tail_reads != expected {
                    return Err(format!("tail read {tail_reads} rows, expected {expected}").into());
                }
                fetched = tail_reads.to_string();
                let list = ws.list("inbox", "threads").ok_or("missing list")?;
                let last = list
                    .rows
                    .last()
                    .and_then(|n| n.semantic_action())
                    .ok_or("missing last action")?;
                if last.id != format!("thread/{}", (count - 1 + source.shift) % count)
                    || !ws.problems().is_empty()
                {
                    return Err("wrong final conversation".into());
                }
                ws.set_list_window("inbox", "threads", ListWindow::FIRST);
            }
            println!("{mode},{count},{sample},{elapsed},{reads},{tail},{fetched}");
        }
    }
    Ok(())
}
