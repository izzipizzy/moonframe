//! One private request at a time. Only the client side may wait for I/O.

use {
    crate::window_agent::error,
    moonframe_core::{CaptureError, ReplayJob, ReplayedEdit},
    serde::de::{Deserializer, MapAccess, Visitor},
    serde_json::{Map, Value},
    std::{
        fmt,
        io::{self, BufRead, Read, Write},
        sync::{
            Arc, OnceLock, Weak,
            atomic::{AtomicBool, Ordering},
            mpsc::{self, Receiver, SyncSender},
        },
    },
};

type Wake = Arc<dyn Fn() + Send + Sync>;

struct Request {
    input: Value,
    reply: SyncSender<Value>,
    replay: Replay,
}

// Only the trusted stream worker can carry this continuation. Neither
// the job nor its result is a wire value.
pub(super) enum Replay {
    Inline,
    Prepare(SyncSender<ReplayJob>),
    Finish(Box<Result<ReplayedEdit, CaptureError>>),
}

pub(super) struct Reply<'a> {
    link: &'a Link,
    pending: Option<(SyncSender<Value>, Value)>,
}

impl Reply<'_> {
    pub(super) fn publish(self) {
        if let Some((reply, response)) = self.pending {
            self.link.busy.store(false, Ordering::Release);
            let _ = reply.try_send(response);
        }
    }
}

struct Link {
    wake: OnceLock<Wake>,
    bound_or_closed: AtomicBool,
    busy: AtomicBool,
}

impl Link {
    // Called once after publishing the waker and once after client close.
    // Whichever happens second schedules cleanup. Only the UI ever writes
    // the OnceLock, so installation cannot wait for a worker to initialize it.
    fn wake_on_disconnect(&self) {
        if self.bound_or_closed.swap(true, Ordering::AcqRel)
            && let Some(wake) = self.wake.get()
        {
            wake();
        }
    }
}

pub(super) struct Endpoint {
    connected: Arc<AtomicBool>,
    ready: SyncSender<()>,
    requests: Receiver<Request>,
    link: Arc<Link>,
}

/// The unique client for one window. Move it to a worker to serve private
/// streams or use [`Self::submit`] and check the receiver after a UI turn.
/// Dropping the client tells the window to release the session.
pub struct AgentClient {
    connected: Arc<AtomicBool>,
    ready: Receiver<()>,
    requests: SyncSender<Request>,
    // A worker blocked on input must not keep the window's waker alive.
    link: Weak<Link>,
}

pub(super) fn channel() -> (Endpoint, AgentClient) {
    let connected = Arc::new(AtomicBool::new(true));
    let (ready, installed) = mpsc::sync_channel(1);
    let (requests, receiver) = mpsc::sync_channel(1);
    let link = Arc::new(Link {
        wake: OnceLock::new(),
        bound_or_closed: AtomicBool::new(false),
        busy: AtomicBool::new(false),
    });
    let client = AgentClient {
        connected: connected.clone(),
        ready: installed,
        requests,
        link: Arc::downgrade(&link),
    };
    (
        Endpoint {
            connected,
            ready,
            requests: receiver,
            link,
        },
        client,
    )
}

impl Endpoint {
    pub(super) fn bind(&mut self, wake: Wake) {
        if self.link.wake.set(wake).is_ok() {
            self.link.wake_on_disconnect();
            let _ = self.ready.try_send(());
        }
    }

    pub(super) fn connected_flag(&self) -> Arc<AtomicBool> {
        self.connected.clone()
    }

    // A reviewer can outlive the window. Do not keep its event loop alive.
    pub(super) fn review_wake(&self) -> impl FnOnce() + Send + 'static {
        let link = Arc::downgrade(&self.link);
        move || {
            if let Some(link) = link.upgrade()
                && let Some(wake) = link.wake.get()
            {
                wake();
            }
        }
    }

    pub(super) fn disconnected(&self) -> bool {
        !self.connected.load(Ordering::Acquire)
    }

    pub(super) fn drain(&mut self, answer: impl FnOnce(Value) -> Value) {
        self.answer_with_replay(|input, _| answer(input)).publish();
    }

    // Keep the request in flight until the window has also processed any
    // private review decision. A reply can let the peer immediately close.
    pub(super) fn answer_with_replay(
        &self,
        answer: impl FnOnce(Value, Replay) -> Value,
    ) -> Reply<'_> {
        let pending = self
            .requests
            .try_recv()
            .ok()
            .filter(|_| !self.disconnected())
            .map(|request| (request.reply, answer(request.input, request.replay)));
        Reply {
            link: &self.link,
            pending,
        }
    }
}

impl Drop for AgentClient {
    fn drop(&mut self) {
        self.connected.store(false, Ordering::Release);
        if let Some(link) = self.link.upgrade() {
            link.wake_on_disconnect();
        }
    }
}

impl AgentClient {
    /// Queue one request without waiting. Returns `unbound` before install,
    /// `busy` while queued or answering, and `disconnected` after close.
    /// Closing the window also disconnects pending reply receivers.
    /// Send an object with one or two string fields (keys up to 64 bytes,
    /// values up to 1,024), or an action request with up to six fields
    /// and a 4,096-byte id. Other shapes return `invalid_request` without
    /// waking the UI.
    pub fn submit(&self, input: Value) -> Result<Receiver<Value>, &'static str> {
        self.enqueue(validate(input)?, Replay::Inline)
    }

    fn enqueue(&self, input: Value, replay: Replay) -> Result<Receiver<Value>, &'static str> {
        let link = self.link.upgrade().ok_or("disconnected")?;
        let wake = link.wake.get().ok_or("unbound")?;
        if link.busy.swap(true, Ordering::AcqRel) {
            return Err("busy");
        }
        let (reply, receiver) = mpsc::sync_channel(1);
        self.requests
            .try_send(Request {
                input,
                reply,
                replay,
            })
            .map_err(|_| "disconnected")?;
        wake();
        Ok(receiver)
    }

    fn exchange(&self, input: Value) -> Result<Value, &'static str> {
        let send = |input, replay| {
            self.enqueue(input, replay)?
                .recv()
                .map_err(|_| "disconnected")
        };
        if !matches!(input["method"].as_str(), Some("preview" | "propose")) {
            return send(input, Replay::Inline);
        }
        // The UI hands back at most one job before acknowledging preparation.
        // Waiting for the acknowledgement also ensures the slot is free before
        // we submit the result. Only the final reply reaches the peer.
        let (tx, rx) = mpsc::sync_channel(1);
        let answer = send(input.clone(), Replay::Prepare(tx))?;
        match rx.try_recv() {
            Ok(job) => send(input, Replay::Finish(Box::new(job.run()))),
            Err(_) => Ok(answer),
        }
    }

    /// Serve private JSON Lines on a background thread. Wait for window
    /// installation on the first well-formed request. Flush each reply
    /// before reading again. Including the line ending, allow 4 KiB or
    /// 32 KiB for targeted actions. EOF and I/O errors end the session.
    /// The host must close or interrupt an idle reader to stop a blocked read.
    pub fn serve(self, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        let mut line = Vec::new();
        let mut ready = Some(&self.ready);
        loop {
            line.clear();
            let size = input
                .by_ref()
                .take(MAX_ACTION_LINE + 1)
                .read_until(b'\n', &mut line)?;
            if size == 0 {
                return Ok(());
            }
            let result = if size as u64 > MAX_ACTION_LINE {
                if !line.ends_with(b"\n") {
                    input.skip_until(b'\n')?;
                }
                Err("line_too_long")
            } else {
                parse_request(&line).and_then(|input| {
                    if let Some(installed) = ready.take() {
                        installed.recv().map_err(|_| "disconnected")?;
                    }
                    self.exchange(input)
                })
            };
            let closed = matches!(result, Err("disconnected"));
            let answer = result.unwrap_or_else(error);
            writeln!(output, "{answer}")?;
            output.flush()?;
            if closed {
                return Ok(());
            }
        }
    }
}

const MAX_LINE: u64 = 4096;
// Allow even a fully escaped 4,096-byte semantic id.
const MAX_ACTION_LINE: u64 = 32 * 1024;

fn parse_request(line: &[u8]) -> Result<Value, &'static str> {
    let request = parse(line).and_then(validate);
    if line.len() as u64 > MAX_LINE
        && !request
            .as_ref()
            .is_ok_and(|value| value.as_object().is_some_and(|fields| fields.len() >= 4))
    {
        return Err("line_too_long");
    }
    request
}

fn validate(input: Value) -> Result<Value, &'static str> {
    let fields = input.as_object().ok_or("invalid_request")?;
    let targeted = matches!(fields.len(), 3..=6);
    if !matches!(fields.len(), 1..=6)
        || fields.iter().any(|(key, value)| {
            let limit = if targeted && key == "id" {
                4096
            } else {
                1024
            };
            key.len() > 64 || value.as_str().is_none_or(|text| text.len() > limit)
        })
    {
        return Err("invalid_request");
    }
    if targeted
        && !crate::window_agent::outcome::valid(&input)
        && crate::window_agent::actions::Request::parse(&input).is_none()
    {
        return Err("invalid_request");
    }
    Ok(input)
}

fn parse(line: &[u8]) -> Result<Value, &'static str> {
    // Value normally keeps the last of two identical keys. Never silently
    // replace a method or revision before the session can validate it.
    struct Object;

    impl<'de> Visitor<'de> for Object {
        type Value = Value;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a request object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
            let mut object = Map::new();
            while let Some((key, value)) = entries.next_entry::<String, String>()? {
                if object.insert(key, Value::String(value)).is_some() {
                    return Err(serde::de::Error::custom("duplicate field"));
                }
            }
            Ok(Value::Object(object))
        }
    }

    let mut json = serde_json::Deserializer::from_slice(line);
    let request = json
        .deserialize_map(Object)
        .map_err(|_| "invalid_request")?;
    json.end().map_err(|_| "invalid_request")?;
    Ok(request)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
