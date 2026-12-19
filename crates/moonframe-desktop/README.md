# Desktop command contracts

A host owns one `Registry` and creates one `Client` per authenticated connection.
Give the connection only its client. Run discovery, admission and all blocking
reads on workers. The registry runs no background tasks or polling timers.

The following worker example uses an in-memory payload and a test sink.

```rust
use moonframe_desktop::*;
use std::{io::Read, sync::Arc};

struct Sink;

impl CommandHandler for Sink {
    fn start(&self, input: AdmittedInput, reporter: Reporter) -> Result<(), Error> {
        let mut bytes = Vec::new();
        input.open()?.read_to_end(&mut bytes).map_err(|_| Error::Denied)?;
        assert_eq!(bytes, [1, 2, 3]);
        reporter.running();
        reporter.complete();
        Ok(())
    }
}

# fn main() -> Result<(), Error> {
let registry = Registry::new();
let client = registry.client();
let player = registry.register("player", CommandSpec::play_wav(), Arc::new(Sink))?;
let selection = ObjectRef::wav("cabinet", "fs", "42")?;
let source = BytesSource::wav("Pacific.wav", vec![1, 2, 3])?;
let _grant = registry.offer(&client, &player, selection.clone(), Arc::new(source))?;
let call = Invocation {
    request: RequestId::random(),
    target: player.target(),
    object: Some(selection),
};
let id = client.invoke(call.clone())?;
assert_eq!(client.invoke(call)?, id);
assert_eq!(client.watch(id, 0)?.recv()?.state, State::Completed);
# Ok(())
# }
```

- Use `discover(&object)` for the selected revision. With no selection, use
  `discover_empty()` for the caller's approved `InputSpec::None` commands.
  Each requires a separate `offer_empty` grant and runs with `object: None`.
- A reference carries identity only. The trusted host checks intent, recipient
  and selection before offering a source. Keep the grant through transfer.
  Admission consumes that approval. A single read must begin within 30 seconds.
  Dropping the grant revokes subsequent reads, including on an open reader.
- Keep the registration for the app or document lifetime, even while the
  palette is closed. Dropping it invalidates old targets and marks unresolved
  operations unknown. Only the original reporter can reconcile the outcome.
- Keep a reporter while working asynchronously. Signal running only after the
  backend accepts the work. Cancellation stays pending until acknowledged.
  A subscription reads the latest snapshot and may skip intermediate progress.
  After `Unknown`, existing and resumed subscriptions can still receive a
  confirmed outcome while a reporter exists. Dropping the last reporter leaves
  unfinished work `Unknown`, even if a reader or unopened input is retained.
  After the last snapshot, `recv` and `try_recv` return `Unavailable` once no
  further updates are possible. Dropping a subscription leaves playback alone.
- An epoch retains up to 1,024 normalized requests. An identical retry returns
  the same operation, and changing its input returns conflict. When full, drain
  work and create a new connection. Losing the epoch ends deduplication.
- Never serialize clients, grants or permits. IDs and decimal counters can be
  serialized. They convey no authority. The crate does not install a host
  adapter, launch a helper or extend Luau or WIT on its own.
