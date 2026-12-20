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

## Collections

A `CollectionRegistry` lets one app page through another's live collection.

```rust,no_run
use moonframe_desktop::*;

# fn source() -> std::sync::Arc<dyn CollectionSource> { unimplemented!() }
# fn main() -> Result<(), Error> {
let registry = CollectionRegistry::new();
let lease = registry.register(HostId::new("host")?, ProviderId::new("files")?, source())?;
let scope = lease.scope(CollectionId::new("folder-1")?);
let client = registry.client();
// Only after the person agreed to share this exact collection.
let _grant = registry.grant(&client, scope.clone(), CollectionAccess::default())?;

// On a worker of the granted caller:
let opened = client.open(CollectionQuery::all(scope.clone()))?;
let page = client.page(&opened.handle, opened.revision, 0, MAX_COLLECTION_PAGE)?;
if let Some(item) = page.items.first() {
    let anchor = CollectionAnchor::new(scope, item.id.clone(), 0);
    let event = client.watch(&opened.handle, opened.revision)?.recv()?;
    match client.seek(&opened.handle, event.revision, &anchor)? {
        Some(offset) => println!("the same object is now at {offset}"),
        None => println!("gone or replaced: select nothing"),
    }
}
client.close(&opened.handle)?;
# Ok(())
# }
```

- A scope, handle, query and anchor name things. Only a `CollectionGrant` held
  by the host authorizes one client for one scope. Searching and hidden items
  need `CollectionAccess` of their own. Dropping the grant ends its handles.
- `page` takes 1 to 256 items at an exact revision. A reported change makes
  that revision `Stale` at once, so a row number never means another object.
  A start beyond the total is `Invalid`. Equal to the total is an empty page.
- `CollectionEvent` carries no rows. After each one, page again and `seek`.
  Events coalesce, and `gap` admits that revisions were skipped or that the
  owner lost notifications. A change the query does not show makes no event.
- A handle that was closed, revoked or lost its owner is `Stale`. Open again:
  `Denied` or `Unavailable` says why it cannot. An owner that fails for now
  serves no old rows, and a waiting watch reports the recovery.
- `CollectionAnchor` is the only collection value meant to be persisted. It
  holds an opaque item ID and a scroll hint, and needs a new grant to resolve.
  Never select whatever now stands at its `offset`.
- To read several pages and a seek that agree, use `client.latest(&handle)`.
  Its `CollectionView` holds one revision still, so it needs no retry however
  often the owner reports changes. It ends with its handle.
- An object the owner cannot tell from a later replacement gets an ID that is
  good for one snapshot only. Show it, but expect `seek` to lose it.
- Build items in `CollectionSnapshot::item`, not when opening. `find` must
  return `None` for a replaced or ambiguous object.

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
