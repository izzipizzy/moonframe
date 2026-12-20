# GPUI shell reload after native Save

In the final eight alternating pairs on macOS, median foreground reload time
fell from **173.245 ms to 0.760 ms** for an edit to the temporary
project's `main.luau`. The median from Cmd-S to the first headless frame
showing that program fell from **400.937 ms to 226.616 ms**. The largest
remaining interval was the wait between the filesystem event and reload.
These unoptimized GPUI tests measure layout in the inspector. They cannot
establish display timing or release performance.

## What changes on Save

The [watcher](../crates/moonframe/src/app/watch.rs) creates a
[shell loader](../crates/moonframe-core/src/workspace/incremental.rs)
for the current workspace roots. The OS callback prepares module changes
off the foreground thread. Only an edit to the active shell qualifies.
A burst retains one pending source and one wake. A later shell preparation
replaces an earlier one, but any other module change makes the entire
burst a full reload. The watcher and a background task share the pending
changes. Neither holds the lock during file reads. The UI never takes it.

After the existing 120 ms debounce the foreground task applies the source
to the current workspace. Shell evaluation, settling and host handling
still run there. The host rechecks Source authority, forwards requests,
checks chrome, updates menus, reports problems and notifies the window.
It preserves the component catalogue, styles, theme and asset caches.
[Menu cleanup](../crates/moonframe/src/app/menu_bar.rs) only retires
unrenewed claims from the owner that reloaded successfully. An unchanged
or superseded preparation skips both cleanup and redraw.

Cmd-R still reloads the entire workspace. So do mixed module bursts,
shell deletion, failed preparation and incompatible shell identity.
Package and provider changes keep their own handlers. A shell edit
accompanying either takes the full path. Full reload still performs
foreground file reads and rebuilds the catalogue.

## Evidence

[The tests](../crates/moonframe/src/e2e/devtools_save/reload.rs) use
the [temporary Source project](reload-gpui.md) with the shipped DevTools
mod and real OS watcher. They check the outcome independently of timing.

- Cmd-S commits `xprivate`. The first frame after applying the shell
  draws that text with fully visible bounds. The native editor and Luau
  still hold `xyprivate`, the baseline is `xprivate` and Save is dirty.
- A second writer replaces the shell after the first watcher callback
  has prepared the saved version. The test waits for the filesystem
  notifications and checks that the first resulting frame shows the
  replacement. The baseline and draft survive.
- A stylesheet event followed by a shell event in one burst causes a
  full reload. Both the new font size and new shell text appear together.
- An atomic replacement with identical bytes reports `Unchanged`.
  The test waits for delivery and drains ready work. The main window's
  inspector frame count stays unchanged.
- The suite also exercises failed writes, manual reloads and menu claims.
  A shell reload leaves an unrelated mod's item, hotkey and corner intact.

## After duplicate revision reuse

A second set of eight alternating pairs used the same baseline and the
final incremental build, including duplicate revision reuse. The
first baseline notification took 266.918 ms. We kept that outlier.
Builds and other tests were running in the background. The direction
and magnitude of the improvement held across both sets. The difference
between sets cannot isolate the effect of sharing a pending revision.

| Interval, median ms | Baseline | Incremental |
| --- | ---: | ---: |
| Event to foreground reload start | 213.570 | 211.918 |
| Foreground reload | 173.245 | 0.760 |
| Reload return to frame observation | 1.224 | 1.280 |
| Reload start to frame observation | 174.483 | 2.022 |
| Cmd-S to frame observation | 400.937 | 226.616 |

The paired reduction was 174.547 ms at the median. All raw values
are microseconds since Cmd-S, with the same definitions as below.

| Pair | Build | Wake | Checked | Event | Start | End | Frame |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | baseline | 1211 | 5856 | 266918 | 484583 | 658944 | 660185 |
| 1 | incremental | 1191 | 5599 | 11501 | 231640 | 232310 | 233577 |
| 2 | incremental | 1364 | 6535 | 14687 | 227358 | 228117 | 229349 |
| 2 | baseline | 1326 | 6271 | 13194 | 228207 | 399562 | 400771 |
| 3 | baseline | 1239 | 5652 | 13265 | 225672 | 397449 | 398661 |
| 3 | incremental | 1372 | 6628 | 12919 | 225767 | 226528 | 227820 |
| 4 | incremental | 1336 | 6384 | 12978 | 223012 | 223832 | 225152 |
| 4 | baseline | 1478 | 6064 | 195195 | 405095 | 577224 | 578459 |
| 5 | baseline | 1315 | 6406 | 12336 | 229179 | 399896 | 401103 |
| 5 | incremental | 1334 | 6164 | 13615 | 222941 | 223686 | 224910 |
| 6 | incremental | 1517 | 6702 | 12358 | 223523 | 224279 | 225412 |
| 6 | baseline | 1327 | 6264 | 12906 | 214519 | 392531 | 393727 |
| 7 | baseline | 1352 | 6804 | 10083 | 215897 | 394690 | 395959 |
| 7 | incremental | 1468 | 6571 | 12174 | 214604 | 215394 | 216711 |
| 8 | incremental | 1447 | 6712 | 13579 | 233551 | 234478 | 235830 |
| 8 | baseline | 1357 | 6444 | 13440 | 228173 | 407381 | 408730 |

## Initial measurement

Eight pairs ran back to back on 15 December 2026. Each row is a fresh
process with a temporary project. The baseline executable was copied
before the changes. The incremental executable includes the shared
`ShellReload` outcomes and GPUI integration. Measurements preceded a
further core change to reuse revisions for duplicate preparations.
These are complete builds from a shared worktree, so contributions from
concurrent changes cannot be isolated. The first pair's slow filesystem
event is included.

| Interval, median ms | Baseline | Incremental |
| --- | ---: | ---: |
| Cmd-S to worker wake | 1.314 | 1.350 |
| Cmd-S to filesystem event | 12.525 | 13.122 |
| Event to foreground reload start | 210.449 | 211.427 |
| Foreground reload | 182.043 | 1.389 |
| Reload return to frame observation | 1.264 | 2.413 |
| Reload start to frame observation | 183.309 | 3.789 |
| Cmd-S to frame observation | 406.579 | 229.179 |

Medians are computed per interval. The median paired reduction from
Cmd-S to observation was 174.676 ms. Reload start to observation reached
9.455 ms in one incremental run. The GPUI test scheduler advances timers by
real time parked in intervals of up to 100 ms. A 120 ms debounce
therefore often takes about 200 ms here. The event-to-start interval
also includes preparation, scheduling and requesting a history snapshot.
The tests do not force a refresh, poll the view or advance the clock.

### Raw elapsed microseconds since Cmd-S

Wake follows the worker posting its reply. Checked includes dispatching
the next key and checking the editor's successful receipt. Event is the
first matching OS callback. Start and end surround foreground handling.
Frame is return from the title notification wait, followed immediately
by verifying one new inspector frame and the visible shell text.

| Pair | Build | Wake | Checked | Event | Start | End | Frame |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | baseline | 1376 | 6684 | 12933 | 221836 | 411364 | 412679 |
| 1 | incremental | 1350 | 6543 | 163612 | 374526 | 378246 | 383981 |
| 2 | incremental | 1325 | 6263 | 13495 | 220053 | 222550 | 227611 |
| 2 | baseline | 1312 | 6020 | 11747 | 231956 | 425169 | 426487 |
| 3 | baseline | 1247 | 5565 | 11635 | 221937 | 411409 | 412674 |
| 3 | incremental | 1312 | 5963 | 12525 | 225550 | 226421 | 227690 |
| 4 | incremental | 1383 | 6585 | 13812 | 231125 | 231870 | 233138 |
| 4 | baseline | 1343 | 6272 | 12117 | 222713 | 410045 | 411313 |
| 5 | baseline | 1356 | 6978 | 13250 | 224375 | 400620 | 401845 |
| 5 | incremental | 1350 | 6312 | 12451 | 224390 | 226983 | 230668 |
| 6 | incremental | 1367 | 6349 | 12738 | 222393 | 223185 | 224479 |
| 6 | baseline | 1310 | 6293 | 13604 | 218745 | 390264 | 391442 |
| 7 | baseline | 1316 | 6402 | 12978 | 229327 | 400229 | 401418 |
| 7 | incremental | 1324 | 6327 | 13481 | 219867 | 220628 | 221890 |
| 8 | incremental | 1638 | 6787 | 12763 | 233023 | 234929 | 238460 |
| 8 | baseline | 1291 | 6583 | 11768 | 215273 | 392027 | 393290 |

## Reproduce

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio \
  -- e2e::devtools_save app::menu_bar::tests --nocapture --test-threads=1
```

For a paired run, save the lib test executables printed by Cargo on
each build. Run each with the following arguments once per pair,
alternating which build runs first. The single-writer test prints
`save_us` on both builds.

```sh
"$binary" e2e::devtools_save::reload::save_reloads_the_first_frame_without_losing_the_next_key \
  --exact --nocapture --test-threads=1
```
