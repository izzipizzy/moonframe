# From native Save to a reloaded shell in GPUI

The [watcher tests](../crates/moonframe/src/e2e/devtools_save/reload.rs)
extend the [Source fixture](save-gpui.md). They use the shipped DevTools
mod, stylesheet and components with a temporary `main.luau` and no user
layer. The shell uses the same Luau string as its title and as a visible
text node. The tests check both independently.

## What happened

1. Pick the shell, open Source, click the native code editor and type
   `x` inside the string. The draft now says `xprivate` while the shell
   still draws `private`. Enable the real [watcher](../crates/moonframe/src/app/watch.rs)
   for this test window. Other headless tests leave it off by default.
2. Press Cmd-S and type `y` immediately. The file worker writes by atomic
   rename. The editor reports `Saved`, clears its ticket and records
   `xprivate` as the baseline. Disk contains that exact program and the
   shell still draws `private`. The editor and Luau state hold `xyprivate`.
   A read-only WindowAgent query and explanation show Save enabled and dirty.
3. The OS reports a change to that exact `main.luau`. The normal watcher
   coalesces events and calls `MoonframeApp::reload`. The test waits on
   GPUI entity notifications for the new shell title. Exactly one main
   window inspector frame has elapsed since reload began. That frame
   contains the new shell-owned text `xprivate` with positive, fully
   visible bounds. The baseline, newer draft and dirty action survive.

Two more cases separate a receipt from what the window eventually shows.

- A second writer atomically replaces the file with a different valid
  program after the receipt and before reload. The first resulting frame
  shows `replacement`. Disk matches it. The baseline remains `xprivate`
  and the draft remains `xyprivate`. Either write may contribute to the
  same notification burst. This tests replacement before reload starts,
  without making any claim about conflict resolution on a later Save.
- With the watcher off, a directory at the target forces the worker's
  rename to fail. The editor reports an error, clears the ticket and
  leaves the draft dirty. The original bytes survive in a backup and
  the shell still draws the original text. Restoring the file and pressing
  Cmd-S again saves the draft and returns the editor to clean.

## Reproduce

From the repository root, run the three cases serially. Each process
prints one `save_us` line per watched case. To include the separate test
that deliberately holds the worker while typing, drop `::reload` from
the filter.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio \
  -- e2e::devtools_save::reload --nocapture --test-threads=1
```

## Measurement boundaries

All columns are elapsed microseconds from just before GPUI dispatches
Cmd-S, measured with `std::time::Instant`. Setup and watcher registration
are outside the interval. From the edit through the observed frame there
is no manual reload, injected file event, forced refresh, UI polling or
manual clock advance.

- **Wake** is recorded on the worker just after posting the reply wake.
  The worker gate from fixture setup is released before Cmd-S.
- **Checked** includes dispatching the next key, draining ready work and
  checking the successful Luau receipt. The worker may finish on either
  side of that key.
- **Event** is the first matching watcher callback in the reload burst.
  It can precede the receipt check.
- **Start** and **end** surround the synchronous host reload call.
- **Frame** records return from the title wait, immediately followed by
  checking the inspector frame number and visible text. This is a
  headless layout observation. Physical presentation and input-to-photon
  latency are outside this test.

GPUI 0.3's test scheduler advances timers by real time spent parked in
up to 100 ms intervals. The production 120 ms debounce can therefore
take about 200 ms here. The event-to-start interval also includes
scheduling and taking the workspace snapshot. The
[workspace reload](../crates/moonframe-core/src/workspace/load.rs)
still reads files and rebuilds the component catalogue synchronously
on the foreground thread. Moving Save to a worker leaves that cost in
place. These unoptimized test runs cannot establish release frame rates.

## Raw observations on macOS, 15 December 2026

Five consecutive invocations of the same test executable with the
`::reload` filter above. All 15 cases passed. The failed rename and
retry case has no timing probe.

| Run | Shell | Wake | Checked | Event | Start | End | Frame |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | replacement | 1952 | 6636 | 12953 | 221113 | 393305 | 394664 |
| 1 | xprivate | 1291 | 6425 | 12491 | 232847 | 425732 | 427036 |
| 2 | replacement | 1220 | 5521 | 12110 | 216276 | 385972 | 387210 |
| 2 | xprivate | 1185 | 6009 | 11841 | 223403 | 430842 | 432264 |
| 3 | replacement | 1394 | 6179 | 13180 | 217618 | 410512 | 411739 |
| 3 | xprivate | 1458 | 6422 | 12085 | 221626 | 415518 | 416965 |
| 4 | replacement | 1197 | 5567 | 11750 | 218070 | 422776 | 424222 |
| 4 | xprivate | 1302 | 6397 | 12614 | 230694 | 442163 | 443501 |
| 5 | replacement | 1181 | 5431 | 11986 | 215945 | 420138 | 421356 |
| 5 | xprivate | 1237 | 6182 | 13024 | 227630 | 396883 | 398229 |

For the five saves without a second writer, the median worker wake was
1.291 ms after Cmd-S. The median frame observation was 427.036 ms.
Measured separately per run, the median gap from event to reload start
was 214.606 ms, reload itself took 193.892 ms and the gap from reload
return to frame observation was 1.346 ms. A separate run of the wider
Save suite on the same shared machine observed 546.865 ms to the frame
for `xprivate` and 1166.586 ms for `replacement`. There is no latency
threshold in the tests.
