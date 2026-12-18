# One mod through the shared watcher API

The [first experiment](module-reload.md) identified a common case where
a small edit rebuilt an unchanged component catalogue. The opt-in
[watcher API](../crates/moonframe-core/src/workspace/incremental.rs)
now handles that case for a leaf mod and its active direct mounts. The
default `ShellLoader::prepare` still accepts only the shell.

## Host contract

1. Keep one `workspace.shell_loader()` per set of roots. On a worker,
   call `prepare_edit(path)` for each relevant event in an opted-in host.
   A missing ticket requires full reload. The read is bounded to 1 MiB
   plus one byte. The worker matches either the logical path or its
   canonical parent and retains the logical source identity.
2. Coalesce only equal `PreparedShell::module_name()` destinations.
   `None` on a valid ticket means the shell. Different mods, shell plus
   mod, dependencies, package changes or uncertain event coverage require
   full reload. If another destination may have superseded a batch already
   taken for delivery, recover with full reload too.
3. Use `apply_shell_reload` for shell tickets. Use `apply_module_reload`
   for a mod, or `apply_module_reload_scoped` when resetting owner-specific
   host resources. Crossed tickets and foreign workspaces return `Full`.
   Both destinations share one generation. A later preparation or manual
   reload supersedes the previous revision. Replacing roots changes the
   workspace identity. Repeated pending notifications for identical bytes
   can share a ticket.
4. The scoped call returns `(ShellReload, Vec<String>)`. Only owners whose
   new code passed its first view are listed, base first and then mounted
   keys in order. `Applied` can have an empty list when only diagnostics
   changed. Keep claims for failed and unchanged peers. `Unchanged`,
   `Superseded` and `Full` return empty lists.

## What is safe to install

The [loader](../crates/moonframe-core/src/workspace/load/module_reload.rs)
requires one absolute ordinary app root and a single regular
`mods/<name>/main.luau` at its resolved location. Shared libraries, entry
scopes, overlays, reserved DevTools and scratch modules, symlinked mod
directories or files, invalid UTF-8, additions and deletions take the
full path. Slots must be live at that path with no pending rollback.

The base and bound mod instances are identified by their actual bindings.
Each changed owner must have an existing leaf view, serializable state,
no pending dirty view and no active view trace. Instances must be mounted
directly in the current, awake view of the shell or a top-level mod.
Detached mod windows require full reload. The staged VM receives the state
and props at delivery and the current list windows. Its metadata must be
stable, subscriptions empty and initialization messages provider-only.
Neither the existing tree nor its replacement may contain an active or
sleeping child instance. This prevents discovering new child files during
installation. A failed eligibility check discards the whole staged group
before any initialization message can escape.

The loader checks the generation again after staging. A successful first
view is installed with its VM, preserving the owner lifetime, counters and
saved-state baseline. One normal settle delivers queued effects. Syntax,
initialization and first-view errors keep that owner's last good VM and
show a diagnostic. Successful peers may advance. A duplicate revision
retries failed owners while skipping healthy peers already running those
bytes. Unrelated initialization effects are intentionally skipped.

This scope assumes a settled workspace and complete change notifications.
File identity checks are not a sandbox or an atomic filesystem snapshot.
Use full reload across concurrent restarts, missed events or ambiguous
aliases. The guard covers the current checked views. A later input,
provider reply or newly visible virtual row may still change the graph
through the regular renderer. Large edits and many instances still do
work on the workspace thread. The opt-in is for host trials.

## Evidence

The [tests](../crates/moonframe-core/src/workspace/load/module_reload/tests.rs)
compare full and scoped Inbox edits across two independently selected
mounts and a base owner. They exercise intervening drafts, rollback,
repair, provider messages, duplicate partial failure, inactive owners,
mixed ticket types and changed roots. A Files check loads the actual
authoring starter and shipped file icon, keeps a 239-pixel pane state and
checks that only the framed mount sends its provider request.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --lib -- workspace::load:: --nocapture --test-threads=1
cargo test --locked --release -p moonframe-core --lib -- --ignored --exact workspace::load::module_reload::tests::measure_inbox --nocapture --test-threads=1
```

The [guarded run](../scripts/explorer/raw/live/module-reload-inbox-guarded-v1.csv)
retains the original paired probe and CSV schema. To extract it, keep
lines beginning with `module_reload,` and strip that prefix. On macOS
arm64, 15 December 2026, four warmups preceded 16 measured pairs in the
same release binary. Each pair wrote one label change before either arm.
Both persistent workspaces shared a temporary app with the shipped style,
248 catalogued components and two mounted Inbox views. Order repeated
full first, module first, module first, full first. Both arms emitted
the same three messages in every pair. Full reload ran five views and
the guarded edit ran three.

| Core work | Minimum ms | Median ms | Maximum ms |
| --- | ---: | ---: | ---: |
| Full reload | 83.659 | 85.347 | 91.529 |
| Loader creation, resolution and read | 0.048 | 0.062 | 0.261 |
| Stage, install and settle | 0.639 | 0.718 | 1.046 |
| Prepare plus apply per pair | 0.702 | 0.793 | 1.286 |

The combined median was 0.782 ms with full reload first and 0.896 ms
with the mod first. Timers ran sequentially in the test thread. They
exclude the write, watcher, worker handoff, output assertions, provider
execution and frame presentation. Keep the original experiment and this
run separate. Machine load varied across runs, so these numbers cannot
isolate the cost of the guards by subtraction.
