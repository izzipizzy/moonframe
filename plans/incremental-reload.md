# Reloading an edited shell

15 December 2026, macOS. A one-line change to a temporary project's
`main.luau` used to rebuild every shipped component. Reusing the loaded
catalogue brought median core work from **65.521 ms to 0.233 ms**.
The [GPUI](incremental-gpui.md) and [Rune](incremental-rune.md)
experiments include the surrounding filesystem and window work.

## Where the time went

Run from the repo root on the same machine, in the same release binary.

```sh
cargo test --locked --release -p moonframe-core --lib -- --ignored --exact workspace::load::tests::measure_shell_reload_stages --nocapture --test-threads=1
```

The [probe](../crates/moonframe-core/src/workspace/load/tests.rs)
loads bundled styles, components and DevTools under a disposable shell.
It alternates the order of the two arms on each pair. Every arm writes
a different label before the timer and checks the rendered text and
diagnostics afterwards. The [raw rows](../scripts/explorer/raw/live/shell-reload.csv)
retain all 18 pairs in execution order. Times are nanoseconds. Empty
fields denote stages outside that arm. Exclude pairs 0 and 1 as warmup.

| Stage | Full median, ms | Shell median, ms |
| --- | ---: | ---: |
| Styles and translations | 0.324 | |
| Component sources | 4.369 | |
| Catalogue and rules | 59.186 | |
| Scopes and demos | 0.001 | |
| Load shell | 0.297 | |
| Modules and instances | 0.791 | |
| Settle and report | 0.410 | |
| Read and prepare | | 0.072 |
| Apply and settle | | 0.158 |
| Total | 65.521 | 0.233 |
| Range | 63.089–76.653 | 0.200–0.440 |

The median per-sample share spent on the catalogue and its rules was
90.55%. The table takes each median independently. The probe charges
both preparation and application serially. Window hosts do the read on
the watcher thread. Neither arm measures event delivery, debounce, layout
or display. This small shell says little about an expensive Luau init.

## Why the first version missed a wake

One atomic save could produce six macOS notifications. Publishing a
revision before reading made a ready edit obsolete while its duplicate
was still being read. Treating stale work as a reason to reload the
whole workspace then restarted unrelated modules.

The [loader](../crates/moonframe-core/src/workspace/incremental.rs)
now publishes a revision after reading. A duplicate path with identical
bytes can share a pending revision. The watcher holds only a weak
reference, and only workers use its lock. The window checks workspace
identity, path and generation, then takes the current Luau state. A newer
input during the read survives. An already running revision does not
repeat initialization. A bad edit keeps the last good view and reports
an error. Fixing it clears the diagnostic even on a return to the
original source.

The hosts keep at most one pending source per watcher. A full reload
wins over shell changes in that burst. Manual reload, missing files,
changed overlays, unsupported paths and other module edits still need
the [full path](../crates/moonframe-core/src/workspace/load.rs). That
path still reads files on the foreground thread. Next, isolate a single
mod with the same rules and verify its mounted instances and scope
against full reload before extending reuse to components.
