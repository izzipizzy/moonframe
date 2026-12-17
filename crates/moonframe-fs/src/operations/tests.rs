#![allow(clippy::unwrap_used)]
use {
    crate::{
        Provider,
        operations::Finished,
        workers::{Event, Workers},
    },
    moonframe_core::Data,
    moonframe_providers::Handle,
    serde_json::{Value, json},
    std::{
        fs,
        path::PathBuf,
        sync::{
            Arc,
            mpsc::{self, Receiver},
        },
        time::Duration,
    },
};

// A real FIFO worker and coordinator. A private home gives the portable
// Trash backend a fresh directory, including on macOS.
struct Session {
    provider: Provider,
    events: Receiver<Event>,
    handle: Handle,
    root: tempfile::TempDir,
    dest: PathBuf,
}

impl Session {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("dest");
        fs::create_dir(&dest).unwrap();
        let (tx, events) = mpsc::channel();
        let mut provider = Provider {
            home: root.path().into(),
            active: dest.clone(),
            workers: Some(Workers::new(&tx)),
            ..Provider::default()
        };
        provider.exchange.owner = Some("browser".into());
        provider.writers.insert("browser".into());
        let handle = Handle::new("fs", root.path(), Data::Nil, Arc::new(|_| {}));
        Self {
            provider,
            events,
            handle,
            root,
            dest,
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        let source = self.root.path().join(name);
        fs::write(&source, b"incoming").unwrap();
        source
    }

    fn send(&mut self, message: Value) {
        self.provider.apply_message("browser", &message).unwrap();
    }

    fn copy(&mut self, paths: &[PathBuf]) {
        self.send(json!({"copy":{"sources":paths,"dest_dir":self.dest}}));
    }

    fn until(&mut self, phase: &str) -> Data {
        loop {
            let event = self.events.recv_timeout(Duration::from_secs(5)).unwrap();
            let finished = matches!(event, Event::Transferred(_));
            self.provider.handle(&self.handle, event);
            let view = self.provider.operations.view();
            if view.get("phase").and_then(Data::as_str) == Some(phase) {
                return view;
            }
            assert!(
                !finished,
                "Missed {phase}: {:?} {view:?}",
                self.provider.last_error
            );
        }
    }

    fn result(&mut self) -> Result<(), String> {
        loop {
            let event = self.events.recv_timeout(Duration::from_secs(5)).unwrap();
            if let Event::Transferred(done) = event {
                let Finished { result, .. } = done.as_ref();
                let outcome = result.clone();
                self.provider.handle(&self.handle, Event::Transferred(done));
                return outcome;
            }
            self.provider.handle(&self.handle, event);
        }
    }

    fn action(&mut self, job: &Data, action: &str) {
        self.send(json!({"operation":{"action":action,"id":job.get("id").unwrap().as_i64(),"item":job.get("item").unwrap().as_i64()}}));
    }
}

#[test]
fn cancel_between_items_and_retry_only_unfinished_sources() {
    let mut s = Session::new();
    let first = s.file("a");
    let other = s.file("b");
    let last = s.file("c");
    fs::write(s.dest.join("b"), b"old").unwrap();
    s.copy(&[first, other, last]);
    let conflict = s.until("conflict");
    assert_eq!(conflict.get("done").and_then(Data::as_i64), Some(1));
    s.send(json!({"operation":{"id":1,"item":0,"action":"replace"}}));
    s.action(&conflict, "cancel");
    let canceled = s.until("canceled");
    assert_eq!(canceled.get("retry"), Some(&Data::Bool(true)));
    assert!(!s.dest.join("c").exists());
    s.action(&canceled, "retry");
    let next = s.until("conflict");
    assert_ne!(next.get("id"), conflict.get("id"));
    s.action(&conflict, "replace");
    s.action(&next, "keep");
    let done = s.until("complete");
    assert_eq!(done.get("done").and_then(Data::as_i64), Some(2));
    assert!(!s.dest.join("a 2").exists());
    assert!(s.dest.join("c").exists());
    assert_eq!(fs::read(s.dest.join("b")).unwrap(), b"old");
    assert_eq!(fs::read(s.dest.join("b 2")).unwrap(), b"incoming");
    let Some(Data::VirtualList(rows)) = done.get("results") else {
        panic!("no outcomes")
    };
    assert_eq!(
        rows.get(0).unwrap().get("target").and_then(Data::as_str),
        s.dest.join("b 2").to_str()
    );
}

#[test]
fn skip_and_revalidate_both_names_after_conflict() {
    let mut s = Session::new();
    let src = s.file("name");
    let dest = s.dest.join("name");
    fs::write(&dest, "old").unwrap();
    s.copy(std::slice::from_ref(&src));
    let conflict = s.until("conflict");
    s.action(&conflict, "skip");
    let summary = s.until("complete");
    assert_eq!(summary.get("skipped").and_then(Data::as_i64), Some(1));
    s.copy(std::slice::from_ref(&src));
    let conflict = s.until("conflict");
    fs::write(&dest, "external edit").unwrap();
    s.action(&conflict, "replace");
    let failed = s.until("failed");
    assert_eq!(fs::read_to_string(&dest).unwrap(), "external edit");
    fs::write(&src, "replacement source").unwrap();
    s.action(&failed, "retry");
    assert!(s.result().unwrap_err().contains("changed"));
    assert_eq!(fs::read_to_string(dest).unwrap(), "external edit");
}

#[test]
fn retry_after_real_copy_error_preserves_published_items() {
    let mut s = Session::new();
    let a = s.file("first");
    let b = s.file("second");
    let c = s.file("third");
    fs::write(s.dest.join("second"), b"existing").unwrap();
    s.copy(&[a, b, c]);
    let conflict = s.until("conflict");
    fs::remove_file(s.dest.join("second")).unwrap();
    s.action(&conflict, "replace");
    let failed = s.until("failed");
    assert_eq!(failed.get("done").and_then(Data::as_i64), Some(1));
    s.action(&failed, "retry");
    let done = s.until("complete");
    assert_eq!(done.get("done").and_then(Data::as_i64), Some(2));
    assert!(!s.dest.join("first 2").exists());
    assert!(s.dest.join("third").is_file());
}

#[cfg(target_os = "macos")]
#[test]
fn replace_saves_previous_file_and_put_back_refuses_occupied_name() {
    let mut s = Session::new();
    let src = s.file("record");
    let dst = s.dest.join("record");
    fs::write(&dst, "old").unwrap();
    s.copy(&[src]);
    let conflict = s.until("conflict");
    s.action(&conflict, "replace");
    s.result().unwrap();
    assert_eq!(fs::read(&dst).unwrap(), b"incoming");
    s.send(json!({"put_back":true}));
    assert!(s.result().unwrap_err().contains("Already exists"));
    fs::rename(&dst, s.dest.join("new")).unwrap();
    s.send(json!({"put_back":true}));
    s.result().unwrap();
    assert_eq!(fs::read(dst).unwrap(), b"old");
}

#[cfg(target_os = "macos")]
#[test]
fn trash_undo_redo_and_selective_put_back_use_actual_paths() {
    let mut s = Session::new();
    let src = s.file("file");
    let other = s.file("other");
    let trash = s.root.path().join(".Trash");
    fs::create_dir(&trash).unwrap();
    fs::write(trash.join("file"), "prior").unwrap();
    s.send(json!({"trash":[src,other]}));
    s.result().unwrap();
    assert!(!src.exists());
    assert!(trash.join("file 2").is_file());
    s.send(json!({"replay":false}));
    s.result().unwrap();
    assert!(src.exists() && other.exists());
    assert_eq!(s.provider.operations.trash_count, 0);
    s.send(json!({"replay":true}));
    s.result().unwrap();
    s.send(json!({"put_back":[trash.join("file 2")]}));
    s.result().unwrap();
    assert_eq!(fs::read(&src).unwrap(), b"incoming");
    assert_eq!(fs::read(trash.join("file")).unwrap(), b"prior");
    assert!(!other.exists());
    fs::write(trash.join("other"), "edited in Trash").unwrap();
    s.send(json!({"put_back":true}));
    assert!(s.result().unwrap_err().contains("changed"));
    assert!(!other.exists());
}

#[test]
fn cabinet_p0_conflict_and_outcomes_in_browser() {
    use crate::ui_tests::{cabinet, messages};
    let mut s = Session::new();
    let src = s.file("notes");
    fs::write(s.dest.join("notes"), b"old").unwrap();
    let mut app = cabinet();
    app.set_host("fs", s.provider.snapshot());
    messages(&mut app);
    s.copy(&[src]);
    let conflict = s.until("conflict");
    app.set_host("fs", s.provider.snapshot());
    messages(&mut app);
    let id = conflict.get("id").unwrap().clone();
    app.send(
        "browser",
        "browser",
        Data::map([(
            "operation",
            Data::map([
                ("id", id.clone()),
                ("item", 0.into()),
                ("action", "keep".into()),
            ]),
        )]),
    );
    let request = messages(&mut app).pop().unwrap();
    s.send(moonframe_providers::to_json(&request));
    s.until("complete");
    app.set_host("fs", s.provider.snapshot());
    messages(&mut app);
    app.send("browser", "browser", Data::map([("details", id)]));
    messages(&mut app);
    assert_eq!(app.list("browser", "transfers-1").unwrap().rows.len(), 1);
    assert_eq!(fs::read(s.dest.join("notes 2")).unwrap(), b"incoming");
}
