//! A trusted host binds one preview command and its source. The receiver
//! never gets a path. A session and its private callbacks belong to one window.
// keep-sorted start
mod drop_files;
pub mod shelf;
mod wasm;
// keep-sorted end

pub use {
    moonframe_desktop,
    wasm::{
        ACTIONS_CAPABILITY, CONTROL_LIMIT, DesktopBinding, DesktopCapabilities, OBJECTS_CAPABILITY,
    },
};

use {
    moonframe_core::{Data, DesktopRequest, DesktopScope, Workspace},
    moonframe_desktop::{
        AdmittedInput, BytesSource, CommandHandler, CommandSpec, DesktopClient, Error, Invocation,
        ObjectRef, Registry, Reporter, RequestId, State,
    },
    std::{
        collections::BTreeMap,
        io::Read,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        thread,
    },
};

/// Constructed on dispatch, executed once on a worker.
pub struct Selection {
    pub revision: u64,
    pub read: Box<dyn FnOnce(&AtomicBool) -> Result<Vec<u8>, Error> + Send>,
}

type Capture = fn(&Workspace, &str, &str) -> Result<Selection, Error>;
/// Return only after the receiver has stopped or disconnected.
type Play = fn(&[u8], &str, &AtomicBool, &dyn Fn()) -> Result<State, Error>;

#[derive(Clone)]
pub struct DesktopHost {
    owner: String,
    capture: Capture,
    play: Play,
    busy: Arc<AtomicBool>,
    player_drop: Option<drop_files::PlayerDrop>,
}

const PLAY: &str = "audio.play-object";

fn player_contract(ws: &Workspace) -> bool {
    let [spec] = ws.desktop_commands() else {
        return false;
    };
    spec.id == PLAY
        && spec.title_key == "player.play"
        && spec.scope == DesktopScope::App
        && spec.kind == "audio"
        && spec.representation == "audio/wav"
        && spec.effect == "preview"
}

impl DesktopHost {
    /// Bind only the installed Player contract known by this version of the host.
    pub fn player(
        player: &Workspace,
        owner: &str,
        capture: Capture,
        play: Play,
    ) -> Result<Self, Error> {
        if owner.is_empty() || !player_contract(player) {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            owner: owner.into(),
            capture,
            play,
            busy: Arc::default(),
            player_drop: None,
        })
    }

    pub fn session(&self, ws: &mut Workspace) -> DesktopSession {
        let player_window = self.player_source(ws);
        if player_window {
            if player_contract(ws) && ws.desktop_generation(moonframe_core::SHELL).is_some() {
                ws.set_desktop(true, &["drop_playback"]);
            } else {
                ws.set_desktop(false, &[]);
            }
        } else {
            ws.set_desktop(true, &["playback"]);
        }
        DesktopSession {
            host: self.clone(),
            player_window,
            active_drop: None,
            generation: None,
            requests: BTreeMap::new(),
        }
    }
}

pub struct DesktopSession {
    host: DesktopHost,
    player_window: bool,
    active_drop: Option<Arc<Job>>,
    generation: Option<u64>,
    requests: BTreeMap<String, Arc<Job>>,
}

#[derive(Clone)]
pub struct Reply {
    owner: String,
    generation: u64,
    data: Data,
}

impl Reply {
    pub fn deliver(self, ws: &mut Workspace) -> bool {
        ws.reply_desktop(&self.owner, self.generation, self.data)
    }
}

type SendReply = Arc<dyn Fn(Reply) + Send + Sync>;

struct Job {
    owner: String,
    generation: u64,
    request: String,
    ticket: Option<String>,
    // A local operation alias allows cancel while still reading the file.
    op: String,
    stop: Arc<AtomicBool>,
    running: AtomicBool,
    latest: Mutex<Option<Reply>>,
}

impl Job {
    fn new(owner: &str, generation: u64, request: String, ticket: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            owner: owner.into(),
            generation,
            request,
            ticket,
            op: RequestId::random().as_str().into(),
            stop: Arc::default(),
            running: AtomicBool::new(false),
            latest: Mutex::default(),
        })
    }

    fn emit(&self, send: &SendReply, seq: u64, state: &str, code: Option<Error>) {
        let data = Data::map([
            ("request", self.request.clone().into()),
            ("op", self.op.clone().into()),
            ("seq", seq.to_string().into()),
            ("state", state.into()),
            ("code", code.map_or(Data::Nil, |e| e.code().into())),
        ]);
        let reply = Reply {
            owner: self.owner.clone(),
            generation: self.generation,
            data: Data::map([("desktop", data)]),
        };
        // Only Cabinet can retry. Native drops never replay a reply.
        if self.ticket.is_some()
            && let Ok(mut last) = self.latest.lock()
        {
            *last = Some(reply.clone());
        }
        send(reply);
    }
}

impl Drop for DesktopSession {
    fn drop(&mut self) {
        // This window owns dropped-file playback. Cabinet's admitted
        // selections may outlive their source window as before.
        if let Some(job) = &self.active_drop {
            job.stop.store(true, Ordering::Release);
        }
        self.discard_pending();
    }
}

impl DesktopSession {
    // The player owns admitted playback after the source window goes away.
    fn discard_pending(&self) {
        for job in self.requests.values() {
            if !job.running.load(Ordering::Acquire) {
                job.stop.store(true, Ordering::Release);
            }
        }
    }

    /// Called on the owning window. Callbacks only enqueue, even on immediate rejection.
    pub fn request(
        &mut self,
        ws: &Workspace,
        from: &str,
        request: DesktopRequest,
        send: impl Fn(Reply) + Send + Sync + 'static,
    ) {
        let (generation, request, ticket, command) = match request {
            DesktopRequest::Cancel {
                generation,
                request,
                op,
            } => {
                let job = if self.player_window {
                    self.active_drop.as_ref()
                } else {
                    self.requests.get(&request)
                };
                if let Some(job) = job
                    && job.owner == from
                    && job.request == request
                    && job.op == op
                    && job.generation == generation
                    && ws.desktop_generation(from) == Some(generation)
                {
                    job.stop.store(true, Ordering::Release);
                }
                return;
            },
            DesktopRequest::Choose {
                generation,
                request,
                ticket,
                command,
            } => (generation, request, ticket, command),
        };
        if ws.desktop_generation(from) != Some(generation) {
            return;
        }
        let send: SendReply = Arc::new(send);
        let job = Job::new(from, generation, request.clone(), Some(ticket));
        let reject = |e| job.emit(&send, 1, "failed", Some(e));
        if self.player_window
            || self.host.player_source(ws)
            || from != self.host.owner
            || command != PLAY
        {
            return reject(Error::Denied);
        }
        if self.generation != Some(generation) {
            self.discard_pending();
            self.requests.clear();
            self.generation = Some(generation);
        }
        if let Some(old) = self.requests.get(&request) {
            if old.ticket != job.ticket {
                return reject(Error::Conflict);
            }
            if let Ok(last) = old.latest.try_lock()
                && let Some(reply) = last.clone()
            {
                send(reply);
            }
            return;
        }
        // Never evict a retry token and replay a side effect in the same owner lifetime.
        if self.requests.len() >= 1024 {
            return reject(Error::Busy);
        }
        self.requests.insert(request, job.clone());
        self.start(ws, &job, &send, || {
            (self.host.capture)(ws, from, job.ticket.as_deref().ok_or(Error::Denied)?)
        });
    }

    /// Reserve before capturing so a rejected concurrent attempt neither
    /// touches the source nor replaces the running job's stop flag.
    fn start(
        &self,
        ws: &Workspace,
        job: &Arc<Job>,
        send: &SendReply,
        capture: impl FnOnce() -> Result<Selection, Error>,
    ) -> bool {
        let reject = |error| {
            job.emit(send, 1, "failed", Some(error));
            false
        };
        if self.host.busy.swap(true, Ordering::AcqRel) {
            return reject(Error::Busy);
        }
        let lease = Lease(self.host.busy.clone());
        let selection = match capture() {
            Ok(s) => s,
            Err(e) => return reject(e),
        };
        if !ws.bind_desktop_preview(&job.owner, job.generation, &job.stop) {
            return reject(Error::Stale);
        }
        job.emit(send, 1, "accepted", None);
        let play = self.host.play;
        let worker = job.clone();
        let post = send.clone();
        if thread::Builder::new()
            .name("desktop-preview".into())
            .spawn(move || {
                let result = run(&worker, &post, selection, play);
                drop(lease);
                match result {
                    Ok(State::Completed) => worker.emit(&post, 3, "completed", None),
                    Ok(State::Cancelled) => worker.emit(&post, 3, "cancelled", None),
                    Ok(State::Unknown) => worker.emit(&post, 3, "unknown", None),
                    Err(e) => worker.emit(&post, 3, "failed", Some(e)),
                    _ => worker.emit(&post, 3, "failed", Some(Error::Invalid)),
                }
            })
            .is_err()
        {
            job.emit(send, 3, "failed", Some(Error::Unavailable));
            return false;
        }
        true
    }
}

struct Lease(Arc<AtomicBool>);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct Receiver {
    job: Arc<Job>,
    send: SendReply,
    play: Play,
}

impl CommandHandler for Receiver {
    fn start(&self, input: AdmittedInput, op: Reporter) -> Result<(), Error> {
        let mut stream = input.open()?;
        let mut bytes = Vec::new();
        let mut chunk = [0; 32 * 1024];
        loop {
            if self.job.stop.load(Ordering::Acquire) {
                op.cancelled();
                return Ok(());
            }
            let n = stream.read(&mut chunk).map_err(|_| Error::Denied)?;
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n]);
        }
        drop(stream);
        let result = (self.play)(&bytes, &op.id().to_string(), &self.job.stop, &|| {
            self.job.running.store(true, Ordering::Release);
            if op.running() {
                self.job.emit(&self.send, 2, "running", None);
            }
        })?;
        match result {
            State::Completed => op.complete(),
            State::Cancelled => op.cancelled(),
            State::Unknown => op.unknown(),
            _ => return Err(Error::Invalid),
        };
        Ok(())
    }
}

fn run(job: &Arc<Job>, send: &SendReply, selection: Selection, play: Play) -> Result<State, Error> {
    let bytes = (selection.read)(&job.stop);
    if job.stop.load(Ordering::Acquire) {
        return Ok(State::Cancelled);
    }
    let source = BytesSource::wav("Preview.wav", bytes?)?;
    let registry = Registry::new();
    let client = registry.client();
    let registration = registry.register(
        "player",
        CommandSpec::play_wav(),
        Arc::new(Receiver {
            job: job.clone(),
            send: send.clone(),
            play,
        }),
    )?;
    let (app, source_name) = if job.ticket.is_some() {
        ("cabinet", "fs")
    } else {
        ("player", "drop")
    };
    let object = ObjectRef::wav(app, source_name, &selection.revision.to_string())?;
    let _grant = registry.offer(&client, &registration, object.clone(), Arc::new(source))?;
    let op = client.invoke(Invocation {
        request: RequestId::new(job.request.clone())?,
        target: registration.target(),
        object: Some(object),
    })?;
    let status = client.status(op)?;
    status.code.map_or(Ok(status.state), Err)
}
