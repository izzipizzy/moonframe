# Where startup time goes

16 December 2026 · [Raw observations](../scripts/explorer/raw/startup-phases/) ·
[Probe](../scripts/explorer/startup-phases/) · [Distributions](../scripts/explorer/startup-phases/summary.csv)

**Deferring hidden Rune demos brought the first guest marker forward in
all six paired blocks.** The median paired saving was **268.01 ms**
(range 46.29–461.17 ms). Before first build it saved 265.12 ms
(83.69–428.79 ms). The largest remaining cost on either host was building
the component catalogue. Even the fastest minimal launch took 500 ms.
This VM was slower than the previous round. The new timings describe
this campaign only and cannot partition the earlier 321–463 ms exactly.

The follow-ups measure [catalogue construction](catalogue-cost.md) in
isolation and distinguish [first click response](first-click.md) from
the time it takes the animation to finish. The measurements overlap, so
adding their savings would double count some work.

### Minimal launch, median ms over six fresh processes per arm

| Interval | GPUI | Rune | Rune deferred |
| --- | ---: | ---: | ---: |
| Start to Rust main | 20.66 | 18.66 | 20.78 |
| Workspace through initial reload | 323.96 | 618.44 | 355.98 |
| ↳ Component sources | 11.11 | 10.51 | 10.56 |
| ↳ Catalogue and rule merge | 309.80 | 300.78 | 336.41 |
| ↳ Load demos | 0.014 | 172.95 | 0.014 |
| ↳ Initial settle and reporting | 0.127 | 135.46 | 0.124 |
| Start to first build | 675.55 | 843.28 | 612.13 |
| First element build | 0.067 | 0.071 | 0.062 |
| First build end to guest marker | 177.22 | 124.07 | 118.77 |
| **Start to first marker** | **833.89** | **965.71** | **734.88** |

### Where to spend engineering time

1. **Skip invisible demos on ordinary Rune launches.** Loading them and
   settling the resulting workspace were together comparable to the
   catalogue itself. The existing lazy path removed almost all of both
   costs. Paired workspace saving was 310.11 ms. The gallery regression
   passed when explicitly opened after deferral.
2. **Separate preview work from required catalogue metadata.** The
   [catalogue](../crates/moonframe-core/src/component.rs#L267) visits each
   component, opens a Luau VM in describe, reads metadata and prepares
   previews. The toolbox included 248 top-level Luau component files.
   The measured bracket includes rule merging. It does not isolate the
   preview share. Measure that next before changing load order, since
   styles and tab declarations can affect the first view.
3. **Profile host window creation.** GPUI took 149.01 ms from window
   request to the content closure. Application construction and listener
   registration took 85.31 ms, entering the run callback 33.08 ms,
   kit init 19.64 ms and keys, menus and hooks 19.94 ms. Rune took
   105.29 / 144.02 ms from run to setup and 106.45 / 92.35 ms from
   setup end to first build (current / deferred). Those intervals include
   framework scheduling. They cannot separate Metal from AppKit.
   One GPUI launch spent 841 ms before main. Retain it as a tail, with
   no attribution to app initialization.

### First useful input and idle

All 18 separate click trials recorded one shell send, one settle and a
green response. Median intervals in ms follow.

| Arm | Launch to post | Post to Luau dispatch | Post to green | Launch to green |
| --- | ---: | ---: | ---: | ---: |
| GPUI | 931.80 | 21.84 | 55.26 | 983.33 |
| Rune | 1065.53 | 38.86 | 287.38 | 1332.12 |
| Rune deferred | 830.76 | 35.16 | 279.82 | 1120.07 |

Launch to green improved in five of six pairs (median saving 221.87 ms).
In block three it regressed 64.31 ms. Post to green varied from 57–322 ms
on baseline Rune and 256–307 ms with deferral. The median *paired* change
was +7.67 ms. Do not infer a faster click path. The threshold requires
the whole sampled patch to turn green, so transitions can dominate it.
Shell send to settle stayed under 0.4 ms throughout.

The [trace analysis](../scripts/explorer/startup-phases/report.py) follows
each click to the first element build ending after that Luau update and,
where available, the first drawn submission after that build. It uses
the same clock offset as post to dispatch. The intervals below are
independent medians in ms for the same six first clicks per arm.

| Arm | Post to next build end | Build end to next submission | Submission to sampled green |
| --- | ---: | ---: | ---: |
| GPUI | 28.746 | unavailable | unavailable |
| Rune | 39.255 | 0.200 | 245.803 |
| Rune deferred | 35.430 | 0.216 | 236.544 |

In all six deferred runs, the remaining interval after the first
submission was 215–274 ms. The [submission hook](../crates/moonframe-rune/src/launch.rs#L388)
does not identify frame contents. A submitted frame might still contain
the old color or an intermediate transition. The guest only records
a response once the patch crosses the green threshold. The interval
therefore includes any further app draws, animation, display scheduling
and capture. Do not attribute it to GPU or compositor time. Repeat with
transitions disabled and record the first changed pixel separately
from the final color threshold.

During 1.000–1.015 s idle intervals there were zero app builds in all
18 minimal launches and zero drawn Rune submissions. Median interrupt
wakeups were 6, 4 and 4 respectively. GPUI submission counts remain
unknown. The largest clock bracket was 607 µs and offset drift at most
293 µs in the matched launches. The separate Rune pilots and eight
high-load observations during linking are retained but excluded from
all tables. In those four extra pairs marker savings ranged from 36 ms
to 2.10 s. These measurements use the private switch on pinned source.

## Measurement boundaries

The [previous experiment](native-acceptance.md#fresh-process-to-first-guest-marker)
measured a fresh process with warm file caches. This run keeps the same
one-column magenta Luau app, standard toolbox and release example, built
from 3315d225acc01bd54e473a727c09ab4a18b77316. Private instrumentation
prints epoch microseconds at application boundaries and connects the
existing Workspace reload stage callback. The first Rust statement in
main follows process creation, scheduling, dynamic loading and the Rust
entry path. The spawn call overlaps that interval. There is no isolated
dyld measurement.

The [instrumentation](../scripts/explorer/startup-phases/instrument.py)
adds one private Rune switch. Both arms use identical executable bytes.
Control opens the workspace with capabilities and then hides demos.
The experiment selects Workspace::open_for_window, the GPUI path, then
uses the existing show_demos(gallery) call. Delayed work is paid when
the user opens the component browser. The separate --check path still
loads demos. No gallery opening latency was measured.

The [driver](../scripts/explorer/startup-phases/launch.py) runs all six
permutations of GPUI, Rune and Rune with deferred demos. Each triplet
is one block. Pair by block. Negative differences favor deferral.
Medians of independently summarized intervals need not sum to the total.
The display marker comes from ScreenCaptureKit's first matching display
timestamp, after requiring absence before launch. This is sampled guest
output. No physical scanout, animation completion, 120 Hz or boot-cold
claim follows. Logging, capture, VM scheduling and concurrent builds can
affect all timings.

For the minimal fixture, wait one second after marker callback, then
count trace events and macOS process CPU time and wakeups over a nominal
second. A GPUI build is element construction. Rune additionally reports
drawn submissions. Neither measures every composited display frame.
Use a separate [clickable column](../scripts/explorer/startup-phases/click.luau)
for first input. As soon as the driver receives the marker, it asks the
observer to click. The observer starts a small virtual-display ticker,
checks the foreground PID and window ownership and posts one real mouse
press and release. The normal 300 ms warmup is removed. Green requires a
Luau update and another render. This bounds the first successful response
to that single attempt. No search for the earliest possible input.
Display timestamps can be ahead of callback time, so post timing uses
the driver clock directly.

## Reproduce

Apple Silicon macOS 27.0.1 (26A434), Rust and Cargo 1.100.1. Locked,
offline, thin LTO, 16 codegen units. VirtualMac2,1 guest macOS 27.2
(26B123), 4 vCPU, 8 GiB, single 1280 × 720 point display at 2×.
Only the reserved guest with pre-existing permissions received input.
No user app files. Use fresh paths. Commands omit the enclosing Sheprd
rail and timeout 270 prefix. The initial GPUI build waited behind Rune
and was stopped at final linkage, then the same command completed.

```sh
mkdir -p target/phase-src target/phase16
git archive 3315d225 | tar -xf - -C target/phase-src
s=scripts/explorer/startup-phases
python3 -B "$s/instrument.py" target/phase-src
bash "$s/build.sh" rune
bash "$s/build.sh" gpui
bash "$s/stage.sh"
MF_DEFER_DEMOS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --manifest-path target/phase-src/Cargo.toml --target-dir "$PWD/target" --locked --offline -p moonframe-rune --lib tests::the_gallery_list_answers_while_a_demos_dialog_is_open
```

Transfer target/phase16 into a fresh directory on the reserved guest.
Run the following only there, one bounded batch at a time. The initial
Rune-only series ran during compilation. A guest transfer connection
reset during contention. The files were retained for verified retrieval.

```sh
swiftc -O -parse-as-library marker.swift -o marker
swiftc -O -parse-as-library immediate.swift -o immediate
python3 -B launch.py rune defer > rune-pilot.jsonl
python3 -B launch.py --click rune defer > rune-click.jsonl
python3 -B launch.py rune defer defer rune defer rune rune defer > rune-ab.jsonl
shasum -a 256 gpui rune fixtures/* measure.py launch.py run_native.py marker.swift immediate.swift marker immediate > guest.sha256
set -- gpui rune defer gpui defer rune rune gpui defer rune defer gpui defer gpui rune defer rune gpui
python3 -B launch.py "$@" > launch.jsonl
python3 -B launch.py --click "$@" > input.jsonl
```

Run `python3 -B scripts/explorer/startup-phases/report.py` locally to
regenerate the summary from the recordings. Times use microseconds.
Idle build, submission and wakeup metrics are counts. Raw anchors bracket
epoch time with two monotonic reads. Raw usage pairs are Darwin counters,
including user and system time in nanoseconds. Clock offset drift is
the range of epoch minus bracket midpoint within a launch.
