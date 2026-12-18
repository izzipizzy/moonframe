# A private stream for one window

The host creates a [window agent](../crates/moonframe-providers/src/window_agent.rs)
with a fixed [capture grant](live-capture.md). Give the agent to the initial
window and move its sole client to a worker with two private streams.
The host chooses the peer. The [transport](../crates/moonframe-providers/src/window_agent/transport.rs)
opens no listener, launches no process and accepts no window identifier.

Given a Moonframe builder `app`, an owned buffered reader `input` and an
owned writer `output` that can move to a thread, the setup looks like this.

```rust
use moonframe_core::CaptureGrant;
use moonframe_providers::window_agent::WindowAgent;

let (agent, client) = WindowAgent::new(CaptureGrant {
    owner: "left",
    inputs: &["left"],
});
let app = app.window_agent(agent);
let worker = std::thread::Builder::new().spawn(move || client.serve(input, output))?;
```

Run the app normally. Keep the worker handle for shutdown off the UI thread.
A request piped in before installation waits on the worker until the window
binds its waker or drops the endpoint. Invalid records and empty input need
no window. Most requests queue one wake. The window handles one step
per drain and sends the answer without waiting for the worker.

## Preview across two wakes

For a valid initial `preview` or a [hint proposal](reviewed-edits.md),
the first wake prepares an owned snapshot.
The existing stream worker runs [baseline replay](window-worker.md) in a
fresh VM. The second wake rechecks the grant, owner, revision, list
windows, source, data, tree and reads before staging the candidate. The
peer gets one reply. Neither the snapshot nor the worker result is JSON.
An edit or input that invalidates the draw yields `stale` instead of a
ticket. The [Rune test](../crates/moonframe-rune/src/tests/inbox/window_agent.rs)
types between the two wakes and checks that the new text survives.

The stream worker can temporarily hold private data and cache bytecode.
Run it inside the trusted host. There is only one outstanding request.
The connection waits for replay, while the UI can process other input.
The direct `submit` API, recovery preview and final candidate staging
still execute on the window thread.

## Exchange

Send one UTF-8 JSON object per line. Each reply ends with LF and is flushed
before the worker reads the next record. CRLF works, and EOF terminates a
final nonempty record. To keep the session open, send a newline after each
request and leave the input stream open.

```json
{"method":"status"}
{"method":"verify","revision":"TOKEN"}
{"method":"release","revision":"TOKEN"}
```

Wait for Inspect Element to pick the authorized owner, then get the opaque
revision from a `ready` status and substitute it for `TOKEN`. Before the pick
status reports `waiting`. Send `{"method":"describe"}` for the method list.
Only the session validates methods, permissions and revisions.

The worker accepts up to 4,096 bytes per record, including line endings.
[Action requests](window-actions.md) with four to six fields can use
up to 32 KiB to accommodate escaped IDs.
It drains the remainder of a longer record through LF or EOF and returns
`{"error":{"code":"line_too_long"}}`. Blank lines, malformed UTF-8 or JSON,
trailing content, duplicate keys and invalid shapes return
`{"error":{"code":"invalid_request"}}`. Neither error quotes input or
schedules UI work. Both client APIs require string values.
Decoded keys are at most 64 UTF-8 bytes and values at most 1,024, except
for targeted action IDs which can use 4,096 bytes.

## In-process requests and close

Use `client.submit(serde_json::json!({"method":"status"}))` directly when
the host already handles its own I/O. Check the returned receiver with
`try_recv()` after the window handles the wake. A valid request returns
`Err("unbound")` before installation, `Err("busy")` while another request is
queued or answering, and `Err("disconnected")` after the window closes.
An invalid shape returns `Err("invalid_request")`. Dropping a reply receiver
does not cancel an accepted request.

Dropping the client, including on EOF or an I/O error, disables the picker
immediately and wakes the bound window for cleanup. Closing the window
disconnects pending reply receivers. A worker waiting for installation or
a reply then writes `{"error":{"code":"disconnected"}}` and exits if the
write succeeds. Stream errors propagate to the host. A generic blocking
reader or writer cannot be interrupted by dropping the window. The host
must arrange for the peer to close or interrupt idle or stalled I/O.
The waiting worker holds only a weak reference to the window's waker.

Run the [transport tests](../crates/moonframe-providers/src/window_agent/transport/tests.rs)
with `cargo test --locked -p moonframe-providers --lib -- window_agent::transport`.
They use standard channels, anonymous pipes and a write-only file.
