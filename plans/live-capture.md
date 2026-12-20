# Capturing a live Luau component

15 December 2026. The first edit experiments built another copy of an
application to reconstruct the selected row. That missed a flag present
only in the live inbox. A host can now freeze a drawn owner, replay it
without its workspace, and try a candidate against those very inputs.
An owner is a shell, mod, mounted mod instance or stateful component.
A stateless helper belongs to the owner that drew it.

## Try it on your own app

From the repository root, run this single check against the portable timer.

```sh
just actions --capture --app examples/portable/app --owner shell \
  --input focus --input focus-native --once
```

```json
{"matches":true,"summary":{"inputs":0,"kind":"module","props":false,"reads":2,"state":false,"version":1,"windows":0}}
```

The shell read two keys. Both were absent, so no provider values were
retained. This checks the actual startup view. Omit either input and the
request fails with `denied`. An unsuccessful replay or a mismatch exits
nonzero. Another example is `--app examples/host/app --owner shell
--input lookup --input clock`. To capture a particular instance, use its
exact key, for example `--owner 'shell/flag#two'`. Actions are optional.

Use only a trusted app folder containing `main.luau`. The command starts
a local workspace with the built-in toolbox underneath the app. It loads
and runs that app's Luau, including initialization. It does not load a
user profile, run providers, or attach to an existing desktop process.
The headless host includes the Luau messaging components. The
`component_features` field in `describe` names its fixed feature set.
A JSON request cannot change it.
Live logging by the app can still reach stderr. The one-shot report on
stdout omits identifiers, code, state, props, values and text.

## Follow a changing owner

`just actions --capture --operate` starts the interactive Explorer and
Looks example. The host grants Explorer its `files` input and Looks its
`looks` input. Send one JSON object per line. Replace `FIRST` throughout
with the opaque revision from the first response.

```json
{"method":"revision","owner":"explorer"}
{"method":"capture","owner":"explorer","revision":"FIRST"}
{"method":"replay","owner":"explorer","revision":"FIRST"}
{"method":"invoke","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"FIRST"}
{"method":"replay","owner":"explorer","revision":"FIRST"}
{"method":"release","owner":"explorer","revision":"FIRST"}
```

Both replays return `matches: true`. The second returns `current: false`
because the live owner drew again. A new capture with the old revision
fails. A failed replacement keeps the previous snapshot. A successful
replacement drops it. Release or close the session to let go of its data.
Each process holds at most one saved draw. The interactive protocol also
works with the app flags above when you omit `--once`.

Only startup options set permissions. Read access to semantic actions
can expose IDs such as paths. Keep the session private. Inspection,
capture and local invocation each require their own grant. No request
can add an input, supply code, change the app directory or read a raw
snapshot. Replay runs a fresh VM with logging disabled and no effect
delivery. Raw checked trees are private to the embedding host.

## Embed it in a running application

Both GPUI and Rune accept a [one-use picker](../crates/moonframe-core/src/workspace/capture/picker.rs).
Pass it to the initial window through the host builder. For example,
with an existing `Moonframe` builder called `app` and the backend’s
re-export of `moonframe_core`, keep a private slot for the host to read
after the click.

```rust
use moonframe_core::{CaptureGrant, CapturePicker};
use std::{cell::RefCell, rc::Rc};

let saved = Rc::new(RefCell::new(None));
let receiver = saved.clone();
let grant = CaptureGrant { owner: "explorer#files", inputs: &["files"] };
let app = app.capture_on_pick(CapturePicker::new(grant, move |result| {
    receiver.replace(Some(result));
}));
```

Retain `saved` in host UI state. Start Inspect Element and select a row.
GPUI resolves the innermost owner from the selected node. Rune resolves
the owner when hit testing finishes. The callback receives the result on
the UI thread before the ordinary inspection answer. It should only stash
the result. Do not reenter the window, replay or perform I/O there.
A reported miss, cancellation or wrong owner consumes the grant. A mod
can request inspection, but never receives the private capture. The grant
belongs to the initial workspace and does not follow new GPUI windows.

A host that owns the workspace can call `ws.arm_capture(picker)` directly.
Alternatively, use the following explicit API for a known owner.
A picker or semantic query should keep the revision observed at selection. A host with no action catalog
can get one from `component_revision`. Supply the grant from trusted host
policy separately from the requested owner.

```rust
let grant = CaptureGrant { owner: "explorer#files", inputs: &["files"] };
let revision = ws.component_revision(grant.owner, grant)?;
let saved = ws.capture_component(grant.owner, &revision, grant)?;
let report = saved.summary();
let same_draw = saved.replay()?.matches;
```

The [collector](capture-collection.md) checks grant, draw and resource
limits. It shares immutable loaded source, the library, stylesheet and
read app values. The state and checked view are private copies. The
[replay](capture-replay.md) checks every node and the app read set.
The scope is one owner. Nested mounts need independent authorization.
A full-app read, virtual provider data or unrepresentable state fails
closed. A draw affected by a clock or a hidden upvalue may differ.
Run this synchronously on explicit developer requests, outside rendering.
Replays can consume a full VM budget.

## A failure we now catch before writing

`just live-edit` still creates an isolated candidate to establish what
the edit should do. The [driver](../crates/moonframe-docs/examples/live_edit.rs)
captures Explorer and, in the second scenario, both inboxes independently.
It first requires a baseline replay. Then `current.matches_candidate(&candidate)`
runs the **trusted candidate's** loaded code, library and stylesheet with
the **live owner's** state, props, app reads and list windows. It requires
matching owner, component identity, strictness and read set. It compares
the whole resulting tree to the isolated candidate's expected draw.
The caller must authorize that code to read the captured data.

The [inbox regression](../crates/moonframe-docs/examples/live_edit/conversation.rs)
sets `mine` only in the live draft. The original conditional hides that
difference. One proposed edit now produces different text, another throws.
Both stop with the original file and draw revision untouched. The
[Explorer regression](../crates/moonframe-docs/examples/live_edit/explorer.rs)
also tries an edit that fails only when migrating prior state. Replay
skips initialization, so this failure still requires undo after reload.
Source and selection recover in the test. Edit sites, candidate fixtures
and scenario assertions remain application-specific.

## Measurements

The [native tests and first measurements](capture-hosts.md) use the real
Files mod after a simulated pointer click. A first implementation counted
the debug representation of the entire application stylesheet and cloned
it on every capture. Sharing it across unchanged draws and retaining only
the scoped library eliminated that traversal and copy. The checked view
still has a streaming preflight. Three runs after the change are in the
[raw native samples](../scripts/explorer/raw/live/capture-hosts.csv).
Each has three warmups and 30 samples per host. Times are nearest-rank
p50 / p95 in microseconds, unoptimized builds on the same M4 Max.

| Run | Capture | Replay |
| --- | ---: | ---: |
| GPUI first implementation, repeat | 3,750.04 / 3,868.88 | 533.12 / 703.38 |
| Rune first implementation, repeat | 3,830.46 / 3,998.50 | 497.46 / 705.33 |
| GPUI shared | 47.12 / 69.25 | 383.12 / 631.50 |
| Rune shared | 47.12 / 70.29 | 381.21 / 609.92 |
| GPUI shared repeat | 44.79 / 70.71 | 355.54 / 548.33 |
| Rune shared repeat | 46.71 / 67.38 | 383.75 / 598.33 |
| GPUI final | 45.75 / 51.67 | 367.04 / 392.38 |
| Rune final | 47.75 / 80.79 | 365.46 / 550.58 |

CSV run names in order are `SharedSheet`, `NativeFinal` and `NativePick`.
The last build includes the picker hook. The benchmark times the calls
directly. The end-to-end picker check runs separately after the timer.

The two hosts retained their own geometry and selection and issued no
extra workspace views. Their row origins differ by two points. The timings
cover one file. Machine load varied, including concurrent builds. No
pixel comparison, presentation timing or cross-process transport is implied.

### Ordinary work with capture off

Build `cargo build --locked --release -p moonframe-docs --example authoring`
at `ed2b3f44` and with this change. Run the two binaries back to back
on the same machine. Start with the earlier binary on odd rounds, reverse
on even rounds. Each process alternates explicit and named declarations,
discards three warmups and measures 50 samples per variant. Dispatch
sums ten calls, excluding discovery and assertions. The [raw control
samples](../scripts/explorer/raw/live/capture-control.csv) retain all 19
rounds in nanoseconds. The first 11 compare the core changes before
the native picker hook, 550 samples per cell. Times below are nearest-rank
p50 / p95 in microseconds.

| Release | Reload | Ten dispatches |
| --- | ---: | ---: |
| Explicit before | 165.46 / 277.92 | 417.33 / 453.25 |
| Explicit after | 169.54 / 305.00 | 422.21 / 513.08 |
| Named before | 170.71 / 274.46 | 467.04 / 517.96 |
| Named after | 174.42 / 316.92 | 472.38 / 546.29 |

All four medians rose, by 2.1–2.5% on reload and 1.1–1.2% on dispatch.
The first three rounds had larger differences. Across the eight added
pairs, explicit reload moved from 161.79 to 162.25 µs and named reload
from 167.21 to 168.92 µs. Explicit dispatch p95 still rose from 444.75
to 468.33 µs in that subset. We then repeated eight pairs (rounds 12–19,
400 samples per cell) with the final picker-enabled binaries. The same
baseline binary ran again in each pair.

| Final release | Reload | Ten dispatches |
| --- | ---: | ---: |
| Explicit before | 165.62 / 278.25 | 417.38 / 483.96 |
| Explicit after | 168.75 / 307.62 | 419.71 / 514.50 |
| Named before | 172.08 / 264.58 | 468.08 / 547.58 |
| Named after | 176.17 / 293.54 | 472.12 / 560.62 |

Median reload rose 1.9–2.4% and dispatch 0.6–0.9%. The p95 costs rose
more. This measures a cost on this machine and does not establish which
change caused it. Profile again before putting capture on a routine input
path.

## Verification

The focused runs passed 55 core tests, 26 example tests, 14 GPUI tests
and 7 Rune tests. Rune's separate resize timing experiment stayed ignored.
The [picker tests](capture-hosts.md) use headless native runtimes.
The JSON from `just live-edit` still matches the
[previous result](../scripts/explorer/raw/live/two-components.json)
byte for byte. The release CLI also passed both trusted app checks,
rejected missing grants, replayed a stateful component instance without
actions, and returned a nonzero status for an upvalue mismatch.

```sh
cargo test --locked -p moonframe-core --lib -- view_access workspace::explain vm::tests data::proxy::tests workspace::capture module::tests workspace::scope
cargo test --locked -p moonframe-docs --example live_edit --example actions --example explorer --example authoring
cargo test --locked -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging -- view_access e2e::explorer e2e::component_capture e2e::inspect_context e2e::regressions::the_inspect_shortcut e2e::regressions::escaping_the_inspect
cargo test --locked -p moonframe-rune --lib -- tests::explorer tests::component_capture tests::inspect_picks
```

## Running windows

The [private window agent](window-agent.md) now retains the picked
revision on both hosts. The native tests compare row geometry, focus
and selection through an edit and undo. The client can verify the saved
draw and release the capture. A [separate grant](window-edits.md) enables
a trusted in-memory edit. Portable recordings and disk writes remain
outside the protocol.
