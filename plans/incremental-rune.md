# Rune shell saves with incremental reload

The [Rune watcher](../crates/moonframe-rune/src/watch.rs) gets an owned
[shell loader](../crates/moonframe-core/src/workspace/incremental.rs) when
it starts. The notify callback classifies changed paths and prepares at
most one shell per event on the notification thread. Distinct module paths
in one event require a full reload. A single pending slot keeps the latest
prepared shell across callbacks. Any full reload in the pending burst wins,
including when a later event is shell-only.

The UI checks one atomic flag for pending module changes. It takes the
slot with `try_lock` and releases it before touching the workspace. If the
writer holds the slot it will wake Rune after releasing it. File reads are
outside the lock. There is no debounce, additional thread or idle timer.

At delivery Rune preserves requests queued before the load and keeps the
existing startup request filter and sibling window notification. A handled
shell edit reuses the loaded styles, component catalogue and other mods.
It skips icon reload. Changed shell identity, deletions, other module
changes and manual reload still take the full path. Provider changes retain
their own flag and restart handling.

One atomic Save on macOS produced six callbacks for creation, rename,
metadata and data changes. Initially a duplicate invalidated an in-flight
read and forced a full reload. The shared loader now reuses the pending
revision for identical bytes at the same path. When a genuinely newer
snapshot supersedes a delivery, Rune tries one already queued successor.
Otherwise it waits for the next wake. Neither an unchanged source nor a
discarded revision marks the workspace changed or wakes sibling windows.

## Correctness

- A [real watcher test](../crates/moonframe-rune/src/tests/reload.rs) changes
  the shell by atomic rename. A mod counts how often its initializer runs.
  It stays at one when the new shell appears and reaches two after manual
  reload. The initial tree is renamed into place from outside the watched
  path to isolate late setup notifications. All 50 independent runs passed.
- A [slot test](../crates/moonframe-rune/src/watch.rs#L287) prepares two
  actual file revisions and installs only the latest. It also exercises
  contention and a full reload between two shell changes.
- The [native Save cases](../crates/moonframe-rune/src/tests/save/reload.rs)
  check exact bytes, the first new frame, receipts on either side of reload,
  a newer draft, a failed rename with retry and a higher-layer editor
  replacement. The replacement test waits for the watcher to observe the
  second module before delivering the mixed burst. A notification for
  one file cannot establish that another file has changed.

## Results

15 December 2026, Apple M4 Max, macOS 27.0.1. Unoptimized Rust test
builds on the same machine. The baseline executable was saved before the
watcher and shared loader changes. The updated executable includes the
shared loader and Rune changes. Both use the same temporary shell, shipped
editor and component workload. The shared checkout was active and other
work continued during measurement. The comparison includes concurrent
changes to shared dependencies. It does not isolate individual code changes.

| Elapsed time | Full median (ms) | Incremental median (ms) | Incremental maximum (ms) |
| --- | ---: | ---: | ---: |
| Save to worker post | 1.987 | 2.406 | 5.798 |
| Save to accepted receipt | 2.832 | 3.381 | 10.298 |
| Save to watcher wake | 13.804 | 14.586 | 151.621 |
| Save to changed frame | 201.051 | 15.949 | 152.484 |
| Watcher frame alone | 183.547 | 1.014 | 32.860 |

All 16 full reload frames exceeded 8.33 ms. One incremental frame did
too. That 32.860 ms sample includes everything from entering the Rune
frame to its return. The probe cannot attribute that outlier to a
particular stage. New shell evaluation and workspace settling still run
on the foreground thread, along with frame construction.

Even with incremental reload, 15 of 16 total Save intervals exceeded
8.33 ms. Most of the elapsed time preceded the watcher wake. That interval
includes handling the key and submitting the write, worker and filesystem
activity, notification delivery and source preparation. The worker and
watcher run independently, so subtracting receipt time would not isolate
notification delay. Mixed changes still perform the synchronous full load.
These headless runs omit OS window scheduling, background icon parsing
in test builds, GPU presentation and display latency.

## Measurement

The [existing probe](reload-rune.md) uses the shipped Source editor,
Command-S, the file worker, actual filesystem notifications and the first
changed Rune frame in a new temporary project each time. The same
eight-sample function ran twice per binary in full, incremental,
incremental, full order. No samples were discarded. Each timestamp below
is wall time in nanoseconds since just before queuing Save. The worker post and
accepted receipt are independent of the watcher. The watch timestamp
includes preparation before wake on the incremental path. Frame cost is
the difference between the last two columns.

Build each version with the same profile and keep a copy of the test
executable printed by Cargo. Run the four invocations from the same
checkout with the same components.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-rune --lib --no-run
for binary in "$before" "$after" "$after" "$before"; do
  "$binary" --ignored --exact tests::save::reload::measure_watched_saves --test-threads=1 --nocapture
done
```

```csv
run,sample,post_ns,receipt_ns,watch_ns,frame_start_ns,frame_end_ns
before-1,1,4578333,8031458,163317083,164197625,516277625
before-1,2,2075083,2963667,153535083,153547833,334447292
before-1,3,1845292,2723750,12336292,12346667,193091042
before-1,4,1935792,2780417,153783417,153797625,330120375
before-1,5,1833833,2557625,13818583,13838083,191810042
before-1,6,2098750,2971667,13867042,13887917,200540667
before-1,7,1847541,2671958,13790416,13802458,197876541
before-1,8,3677167,7225459,9619084,9795042,261065625
after-1,1,2373458,3243333,10934333,10951792,12498833
after-1,2,4123042,6409042,15341875,15367167,16812792
after-1,3,2162375,3062083,14514375,14531708,15496416
after-1,4,2165709,3053375,14658167,14683375,15505709
after-1,5,1984542,2828625,14858292,14876834,15665834
after-1,6,1804500,2681916,14090000,14106791,14894833
after-1,7,2276292,3118625,151620667,151642125,152484459
after-1,8,4585167,9219917,16343417,17611667,18674167
after-2,1,5797750,6804375,6788708,6837708,7531666
after-2,2,1670208,2554583,14029292,14051042,14788000
after-2,3,2070250,2874250,24059500,24249959,25067917
after-2,4,4866958,5805292,6284875,6297792,39157833
after-2,5,2438291,7932500,13840916,14032375,16231666
after-2,6,4696541,6740791,27668375,27852666,29159875
after-2,7,4996917,10297583,18268750,18503875,19904792
after-2,8,2630916,3519583,14126666,14188458,15428541
before-2,1,2167500,3175250,12934667,12954875,201561292
before-2,2,1821333,2642417,153580000,153601917,330558625
before-2,3,1879750,2692375,12353500,12382875,187613542
before-2,4,1892667,2648417,12205000,12226667,195247417
before-2,5,2038583,2882625,12887083,12908667,199094458
before-2,6,3414542,4385833,23012417,23260458,279965000
before-2,7,2670750,5058708,14747083,14778250,211037375
before-2,8,1756000,2562750,12913750,12927750,187748500
```
