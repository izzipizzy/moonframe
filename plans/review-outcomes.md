# What happened to my proposal?

On 16 December 2026 the same private client followed a disabled reason edit
through a real write, watcher reload and renderer observation on GPUI and Rune.
A new connection repeated the review for undo after reordering and changing
the query. Neither host measured display presentation.

## Protocol

The [one-shot offer](../crates/moonframe-providers/src/window_agent/actions/prefix.rs#L138)
now returns `proposed`, an opaque `proposal` and the picked `revision`.
Discover `outcome` in `describe`, then echo those two strings on that connection.

```json
{"method":"outcome","proposal":"af543879aab4320e","revision":"852f023f9221695f"}
```

The [receipt](../crates/moonframe-providers/src/window_agent/outcome.rs#L72)
is a latest-state read. Intermediate reads are optional. One private channel
holds at most three events (write, load, draw), with no global index, timer,
redraw or background subscription. A randomized identifier binds the original
revision and both sources. It is for correlation only. The host checks exact
bytes. The connection carries authority. The separate hint protocol is unchanged.

| State | What the client knows |
| --- | --- |
| queued | One host suggestion is outstanding. |
| denied | The host dropped the suggestion without publishing. |
| conflict | The baseline check failed before publication. |
| superseded | A different proposal took priority, or different source loaded after publication. Check `written`. |
| written | The host reported a successful write. Load is still unconfirmed. |
| load_failed | The host observed a load failure after writing. The error stays private. |
| loaded | The host verified the exact path and candidate bytes against all current consumers on a new revision. |

The [client](../crates/moonframe/src/e2e/palette_client.rs#L78) independently
queries the discovered action on the same connection and checks the owner,
action, ID, disabled flag and `loaded_revision`. It cannot read the changed
private text. Only the host checks that text and attests `draw: observed`.
An unobserved draw means no attestation yet. Both test drivers can inspect
a frame before reporting the load, so the order of reads is not frame timing.
Presentation stays `unsupported`.

Foreign IDs, wrong revisions, release, remount and unrelated newer draws
fail closed. A failed reload can leave the same mount broken, in which case
only the recorded failure is available until recovery. The client cannot
decide, publish, supply paths or request arbitrary code. Disconnect removes
its access. The host retains independent review authority. Undo still needs
a successful apply, a fresh grant and pick, preview and separate approval.

## Evidence and limits

[Provider tests](../scripts/explorer/raw/live/review-outcomes-providers.txt)
cover two simultaneous connections with identical picks, dropped and
superseded proposals, changed disk bytes, recovery from a real throwing
initializer, and a replacement that adds one newline after write. That
replacement renders the same text but cannot claim the reviewed load.
The [worker test](../crates/moonframe-providers/src/window_agent/proposal/prefix/tests.rs#L164)
rejects another job's result and a changed peer even when the pick is current.

Single debug runs on the shared machine, in microseconds. The Rune first
frame pick test is a separate run and excluded from these rows.

| Native journey | Capture and replay | Worker comparison | First checked output |
| --- | ---: | ---: | --- |
| [GPUI apply](../scripts/explorer/raw/live/review-outcomes-gpui.txt#L15) | 9868 | 110 | Paint at 256579 µs from review start |
| [GPUI undo](../scripts/explorer/raw/live/review-outcomes-gpui.txt#L41) | 8277 | 109 | Paint at 241624 µs from review start |
| [Rune apply](../scripts/explorer/raw/live/review-outcomes-rune.txt#L40) | 8713 | 115 | Composition commit 16 |
| [Rune undo](../scripts/explorer/raw/live/review-outcomes-rune.txt#L57) | 11894 | 105 | Composition commit 27 |

The GPUI paint times include publication and watcher delay. Rune's first
apply frame still hit the reason directly at only 9 of 21 glyph centers.
The rest hit an ancestor. Draw evidence does not establish settled geometry,
OS accessibility, physical input or presentation.

In the first run only normalization, comparison and the disk read ran on
the worker. Three of the four synchronous capture and replay samples
exceeded 8.33 ms. The recordings above retain those original measurements.

## Follow-up on 16 December, both VMs on the worker

[Core preparation](../crates/moonframe-core/src/workspace/capture/edit/library/job.rs#L61)
validates the host grants, source and complete consumer set. Each draw
contributes its program, approved app reads, state, props, list windows,
strictness, styles, expected tree and a [plain interface](../crates/moonframe-core/src/module.rs#L403).
The immutable loaded source map and translation resources remain available
for dynamic imports and locale lookups. No live VM, closure, provider or
workspace crosses threads.

The [worker](../crates/moonframe-core/src/workspace/capture/edit/library/job.rs#L113)
reconstructs the baseline and checks the exact tree and read set. It
replays the replacement in fresh VMs, checking the interface, reads,
state, props, diagnostics and tree budget. Initialization stays off.
The [prefix job](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L371)
then checks every tree for permitted differences. The host requires the
matching ticket. [Approval](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L413)
rechecks the original draws, consumer membership, loaded path, exact
source and fresh disk bytes. Publication independently checks displaced
bytes. Headless callers can still run the same job synchronously.

Single debug samples in microseconds for the apply and fresh undo journey.
The Rune first-frame pick control has its own additional apply sample.

| Journey | Host capture and snapshot | Worker replay and comparison | Host revalidation |
| --- | ---: | ---: | ---: |
| [GPUI apply](../scripts/explorer/raw/live/review-replay-gpui.txt#L16) | 517 | 6749 | 142 |
| [GPUI undo](../scripts/explorer/raw/live/review-replay-gpui.txt#L44) | 491 | 6291 | 121 |
| [Rune apply](../scripts/explorer/raw/live/review-replay-rune.txt#L42) | 963 | 11427 | 270 |
| [Rune undo](../scripts/explorer/raw/live/review-replay-rune.txt#L61) | 1134 | 12540 | 233 |

The [test driver](../crates/moonframe/src/e2e/palette_review.rs#L209)
checks worker thread identity and releases the workspace while the job is
outstanding. The client verifies a second queued reply before the driver
collects the result. The worker may already have finished by that read.
The driver waits for deterministic verification outside the window borrow.
A live host should resume on completion. Worker timings exclude thread
startup and the disk read. Revalidation includes a shell tree assertion.
These unpaired samples isolate where work ran. They cannot establish a
release speedup, uninterrupted frame delivery or screen presentation.

[Core cases](../crates/moonframe-core/src/workspace/capture/edit/library/tests.rs#L352)
cover different state per instance, invalid programs deferred to the
worker, interface drift, hidden closure state, unexpected reads, mutation,
new consumers and replay after the workspace and files are gone. Both
native transcripts passed the receipt and redaction audit again.

## Reproduce

Starting at 6df26c21, 24 unit and transport tests, two integration cases,
one GPUI and two Rune tests passed. Formatting and workspace Clippy passed.
Cargo reported missing native libtorrent and a future compatibility notice
for block 0.1.6. The transcript files keep test output without build paths.
A JSON audit checked the proposal and revision echoes, ordered states and
absence of fixture secrets on the wire. Other renderer lines use synthetic
fixture text. The [archive](renderer-benchmarks.md) includes all five recordings.
Its tests replay the request and reply sequences from both campaigns.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail=/Applications/Sheprd.app/Contents/MacOS/sheprd
"$rail" chat rail run --name review-verified -- cargo test --locked --offline -p moonframe-providers --lib --test palette_review -- window_agent::tests::prefix window_agent::proposal::prefix window_agent::transport connected_client_verifies only_the_host_can_publish --nocapture --test-threads=1
"$rail" chat rail run --name review-final-gpui -- cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- e2e::command_palette::journey::pick_to_undo --nocapture --test-threads=1
"$rail" chat rail run --name review-final-rune -- cargo test --locked --offline -p moonframe-rune --lib -- command_palette::journey:: --nocapture --test-threads=1
"$rail" chat rail run --name outcome-fmt-final -- timeout 270 cargo +nightly-2026-06-20 fmt --all -- --check
"$rail" chat rail run --name outcome-clippy-final -- timeout 270 cargo clippy --all --benches --tests --examples --all-features --locked --offline
```

The follow-up passed 32 focused tests across core, providers, GPUI and Rune.
These commands use the same environment and rail path as above.

```sh
"$rail" chat rail run --name replay-core-checks -- timeout 265 cargo test --locked --offline -p moonframe-core --lib -- workspace::capture::edit::library::tests::stateful_consumers workspace::capture::edit::library::tests::replay_outlives workspace::capture::edit::library::tests::worker_rejects --nocapture --test-threads=1
"$rail" chat rail run --name replay-provider-checks -- timeout 265 cargo test --locked --offline -p moonframe-providers --lib --test palette_review -- window_agent::tests::prefix window_agent::proposal::prefix window_agent::transport connected_client_verifies only_the_host_can_publish --nocapture --test-threads=1
"$rail" chat rail run --name replay-gpui -- timeout 265 cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- e2e::command_palette::journey::pick_to_undo --nocapture --test-threads=1
"$rail" chat rail run --name replay-rune -- timeout 265 cargo test --locked --offline -p moonframe-rune --lib -- command_palette::journey:: --nocapture --test-threads=1
"$rail" chat rail run --name replay-fmt -- timeout 270 cargo +nightly-2026-06-20 fmt --all -- --check
"$rail" chat rail run --name replay-focused-lint -- timeout 270 cargo clippy --locked --offline --no-deps -p moonframe-core -p moonframe-providers --lib --tests --all-features
```
