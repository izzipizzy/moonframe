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

## Application discovery, typed shelf and foreign exports

- `AppDirectory` wraps a host `Registry` with an `AppPolicy` admitting
  `AppIdentity::TrustedChild` or exact `AppIdentity::AuthenticatedPackage`
  records (never a raw socket path, process name or Unix UID). `AppLease::reload`
  validates every command and handler before swapping generations, keeping the
  previous registrations intact on error.
- `AppDirectory::choose` sorts equal titles by stable ID and returns
  `Choice::Ambiguous` when two or more eligible receivers match without a saved
  preference. Mint a fresh recipient-bound `Grant` strictly for the chosen
  receiver via `AppDirectory::offer_to`; never infer a receiver from window focus.
  Resolve durable `Shortcut` values against live instances on use.
- `Shelf` stores ordered display references only (`stage`, `list`, `remove`,
  `revoke`, `resolve`, `relink`), never paths, bytes or stored permits. Each
  independent source registers a `ShelfOwner` under its `(HostId, ProviderId)`
  `OwnerLease`. Dropping the lease marks staged items `Offline`; TTL expiry or
  owner staleness marks them `Expired` (removable or relinkable); explicit
  revocation marks them `Revoked`. `resolve` releases the shelf lock before
  asking the owner again.
- `ExportRegistry` converts a freshly resolved object into a standard
  `ExportedPayload` (`media_type`, sanitized basename and bounded bytes) for
  unprivileged foreign consumers via `WavExportAdapter`, `PlainTextExportAdapter`
  or custom `ExportAdapter`s. `export_from_shelf` re-validates through the shelf
  and fails closed on offline, expired or revoked entries.

## Connected components and transport subscriptions

- `ComponentRegistry::export` binds a validated `ComponentSpec` (ID, version,
  bounded `SizeConstraints`, public read-only `StateSchema` and allowed
  `TransportCommandKind`s) to one active `OperationId` and `TransportController`.
  Dropping the `ComponentExport` lease revokes all mounts without replaying audio.
- `ComponentRegistry::mount` attaches a viewer under an explicit `MountBinding`
  whose allowed commands are intersected with the export's spec (empty for a
  read-only mount). Unknown component versions mount as a safe read-only
  `Unavailable(Unsupported)` view with zero allowed commands.
- `MountedComponent::send` rejects terminal and `Unknown` exports before calling
  the controller, rejects mismatched-`op` controller replies with `Invalid`, and
  never allows a stale reply to overwrite a newer seek or terminal state.
- `TransportSubscription` coalesces updates to the latest snapshot, delivers
  zero wakeups while hidden (`set_visible(false)`), delivers one coalesced
  snapshot on unhide, and wakes blocked hidden or incompatible subscribers
  immediately with `Unavailable` on revoke, disconnect, drop, or terminal state.
- On Unix, `transport::serve_controlled` and `Peer::play_controlled` opt into
  interactive pause, resume, seek and status frames over the same private socket
  pair while keeping `transport::serve` and `Peer::play` unchanged. While
  paused, both peers block on socket `read()` with zero idle polling.

## Undo receipts

- `UndoHistory` keeps the undo and redo of one target for one owner. Give each
  document, layout and player its own, with a `HistoryKind` and an `UndoTarget`
  that returns its revision. A seek or new typing then leaves a layout receipt
  valid, and undoing the layout leaves both alone.
- `record` takes a completed `Snapshot` and a `Change` whose `after` is still
  current. It refuses unfinished work with `Invalid` and an `InverseEffect` of
  `Overwrite`, `Delete` or `External` with `Unsupported`. Offer no Undo then.
  It answers `Stale` if another change, undo or `boundary` finished while it
  asked for the revision, so a late call never displaces newer receipts.
- Callbacks run without the history's lock, including an inverse's destructor.
  They may call the history, which answers `Busy` during an undo.
- `check` asks whether a receipt would apply. `undo` takes the revision the
  caller last saw, checks every item again, and calls `Inverse::apply`, which
  compares the revision under the owner's own lock. A refusal changes nothing
  and keeps the receipt.
- An undo that ran returns `inverse`, the redo. With `failures` it ran in part:
  show each one, and offer `remaining` to retry only those items.
- Receipts name an inverse and carry no authority of their own. Another
  history answers `Denied`, even under the same owner name. They cannot be
  serialized, and end with the history, at a `boundary` or after 32 newer ones.
- `moonframe_fs::undo::Relocation` (feature `desktop`) is the inverse of a batch
  of moves or renames. It compares each item's identity and folders and never
  replaces an existing entry. Deleted and overwritten files have no inverse.
- `moonframe_providers::desktop::review` (feature `desktop`) reviews, publishes
  and undoes a component's layout. See [Desktop commands](../../docs/desktop-commands.md).
