//! Cabinet navigation is local to each main window. The primary provider
//! keeps the normal publication path. Secondary coordinators answer only
//! their own window, even for asynchronous watcher and transfer updates.
use {
    crate::{Data, Handle, Native, natives::file_session},
    moonframe_providers::{Event, Origin},
    std::sync::Arc,
};

pub(super) struct Windows {
    moves: moonframe_fs::ClipboardMoves,
    first: Box<dyn Native>,
    others: Vec<(Origin, Box<dyn Native>, Handle)>,
}

impl Windows {
    pub(super) fn new() -> Self {
        let moves = moonframe_fs::ClipboardMoves::default();
        Self {
            first: file_session(moves.clone()),
            moves,
            others: Vec::new(),
        }
    }
}

impl Native for Windows {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        self.first.start(host)
    }

    fn tick(&mut self, host: &Handle) {
        self.first.tick(host);
    }

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        let origin = host.origin();
        if from == "@window" {
            self.others.retain(|(id, ..)| *id != origin);
            if message.as_str() == Some("close") {
                return;
            }
            let shared = host.clone();
            let mut settings = host.settings().clone();
            if let Data::Map(fields) = &mut settings {
                // The MCP grant is process-wide. Never let a second window
                // change the first window's shared directory.
                fields.remove("assistant");
                if let Some(path) = message.as_str() {
                    fields.insert("start".into(), path.into());
                }
            }
            let local = Handle::new(
                host.name(),
                host.dir(),
                settings,
                Arc::new(move |event| {
                    if let Event::Published { data, .. } = event {
                        shared.send_to_origin(origin, "@window", data);
                    }
                }),
            );
            let mut session = file_session(self.moves.clone());
            if let Err(error) = session.start(&local) {
                host.send_to_origin(origin, "@window", Data::map([("error", error.into())]));
                return;
            }
            self.others.push((origin, session, local));
            return;
        }
        if let Some((_, session, local)) = self.others.iter_mut().find(|(id, ..)| *id == origin) {
            session.receive(local, from, message);
        } else {
            self.first.receive(host, from, message);
        }
    }
}
