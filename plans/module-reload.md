# Reloading one Luau mod and its mounts

On 15 December 2026, the median core cost of editing a small Inbox mod
was **1.296 ms** for one prepared edit and **121.076 ms** for a full
reload. Both workspaces ran the same new source for the base mod and
two independently selected conversations. This is a
[test-only experiment](../crates/moonframe-core/src/workspace/load/module_reload.rs).
The production loader and both window hosts still use their existing paths.

## What the experiment accepts

The caller supplies a complete batch of changes. Every path must refer to
the same existing `mods/<name>/main.luau` in one ordinary absolute app
root. The worker checks the resolver and file types and reads at most
1 MiB plus one byte. Mixed changes, shared components, styles, the shell,
overlays, entry scopes, reserved DevTools and scratch mods, symlinked mod
directories or source files, deletion, invalid UTF-8 and oversized edits
all request full reload. A new mod also requires discovery by full reload.

A batch shares the workspace's shell generation. Starting another batch,
reloading manually or replacing the roots invalidates old work. Delivery
checks workspace identity, then checks the base slot and every matching
`InstanceOf::Mod` binding for a live module, the same source path and
no pending rollback. Preparation returning `None` or delivery returning
`Full` tells the caller to reload the entire batch. Healthy duplicates
skip both initialization and view work.

Every affected slot loads the same bytes with its own current state and
props before one normal `settle()`. The [tests](../crates/moonframe-core/src/workspace/load/module_reload/tests.rs)
prepare an edit on a worker, change a draft before delivery, and check
independent selections, rendered trees, state, diagnostics, source paths,
host requests and ordered provider messages against full reload. A syntax
error keeps all three last-good views. A first-view error in just the
left mount rolls back that mount and suppresses its initialization
message. Input to the surviving version persists through repair.

**Unrelated initialization effects differ intentionally.** A separate
test gives the peer its own provider message. Only full reload repeats
that message. Both paths still produce the same three Inbox messages.

## Paired release run

Run from the repository root.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --lib -- workspace::load::module_reload --nocapture --test-threads=1
cargo test --locked --release -p moonframe-core --lib -- --ignored --exact workspace::load::module_reload::tests::measure_inbox --nocapture --test-threads=1
```

[Raw nanoseconds](../scripts/explorer/raw/live/module-reload-inbox-v1.csv)
are the lines beginning with `module_reload,` with that prefix removed.
The run used macOS 27.0.1 on arm64 in a shared development environment.
Two persistent window-mode workspaces shared one temporary project with
the bundled stylesheet, 248 catalogued components, a synthetic shell,
Inbox and a quiet peer. Each mount used the shipped `conversation-list`
with two rows and a different feed, draft and selection. Component demos
were closed. One label alternated between two values, written once per
pair before either timer. Full reload ran first, second, second, first
in each block of four. The file retains four warmups followed by 16
measured pairs. Each revision ran first equally often in both arms.

| Core work | Minimum ms | Median ms | Maximum ms |
| --- | ---: | ---: | ---: |
| Full `Workspace::reload()` | 112.045 | 121.076 | 136.904 |
| Begin batch, resolve and read | 0.044 | 0.066 | 0.262 |
| Apply through settle | 0.824 | 1.206 | 1.932 |
| Prepare plus apply, summed per pair | 0.885 | 1.296 | 2.193 |

The combined median was 0.995 ms when full ran first and 1.552 ms when
the module ran first. All measured pairs ran five views on full reload
and three on the experiment. Output checks ran after both timers.
The benchmark runs preparation and application sequentially in the test
thread. It excludes the edit write, notification, worker handoff, host
effect execution, native rendering and display. These results apply to
this small mod with a large unchanged component catalogue.

## Repeat on the same machine

A [second run](../scripts/explorer/raw/live/module-reload-inbox-repeat-v1.csv)
with the same ordering and four warmups gave 16 more measured pairs.
Median full reload took **98.488 ms**. Median preparation plus application
took **1.020 ms**. The maximum combined time was 1.241 ms. Both runs
shared the machine with other development work. Keep them separate in
the [chart data](../scripts/explorer/tables/comparisons.csv) under
`module-reload`. Compute the combined distribution by adding stages
within each pair before finding the median.

## Before enabling this in a host

- Prove complete watcher batches across renames, aliases, overlapping
  shell edits and dependency changes. A generation cannot detect a
  filesystem change the caller missed. Keep a full fallback for ambiguous
  resolution, concurrent restarts and mixed batches.
- Decide how to handle repeated notifications for a partially failed
  revision. Retrying all owners can repeat effects of successful peers.
  Test subscriptions and host resource ownership across these retries.
- Exercise changing mount graphs. A newly discovered instance can still
  load from disk during settlement. Keep that work off the UI thread
  before shipping and measure through a real host frame.
