# Corrected GPUI activation under live input and dense redraws

**The [upstream-compatible correction](../scripts/explorer/binding-suite/gpui.patch)
kept the required Space-to-Return click and canceled all four invalid
releases from the live regression test.** It delivered all five valid
releases. The two builds delivered all 44 fresh presses exactly once.
In 24 dense pairs the redraw differences depended on build order.
Pointer dispatch saved a median 1.28 µs for both edges.

Use this correction for review in place of the earlier gesture candidate.
The [upstream comparison](binding-suite.md) found that the earlier version
required the same key on release, contrary to GPUI's existing activation
test. Here `revised` in every raw record means the corrected standalone
patch. The earlier live and cost studies use that label for the older patch.

## Guest observations

One launch per build ran the same original nine sequences, then two
additional checks. The table names the Luau message received on release.
Each row listing two inputs represents two trials per build.

| Held sequence | Stock | Corrected |
| --- | --- | --- |
| Pointer or Space, enabled redraw | old | old |
| Pointer or Space, replace callback | new | new |
| Pointer or Space, disable then rebind | new | none |
| Space, matching repeat | old | old |
| Space, repeat after disable and rebind | new | none |
| Space, repeat only | old | none |
| Space down, replace callback, Return up | new | new |
| Space down, disable then rebind, Return up | new | none |

The last two rows isolate the change from the earlier candidate.
With a continuous binding, the corrected counter went **23 → 24 → 24**
across ready, Return up and Space up. Return delivered the current
callback and releasing Space did not deliver it again. After an
interruption the counter stayed **26 → 26 → 26**, then reached 27 and
28 on fresh presses. Stock went **30 → 31 → 31** in that interrupted
trial. The counter distinguishes a new receipt from a stale last label.

The 184 observations kept the same AX target and 180 × 44 point size.
During the disabled revision both AXEnabled and AXPress availability
went away. The keyboard target retained focus. All 36 fresh presses
from the original workload and eight from the added cases succeeded.
The two guest launches exited the probe successfully and kept the apps
alive through observation. One launch per build limits the evidence for
rare scheduling failures.

[Rendered states](../scripts/explorer/raw/binding-verified/guest.csv) ·
[Guest recordings](../scripts/explorer/raw/binding-verified/guest.jsonl) ·
[Session](../scripts/explorer/raw/binding-verified/session.log) ·
[Cleanup](../scripts/explorer/raw/binding-verified/cleanup.log)

## Dense redraws and dispatch

All times are microseconds. The first two columns are medians of launch
medians. Paired change is the median of corrected minus stock within
each pair. Block change averages neighboring, opposite-order differences
before taking the median. A positive number means corrected took longer.

| Work | Stock | Corrected | Paired change | Middle half | Stock first | Corrected first | Block change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary redraw | 523.96 | 524.40 | +0.59 | −11.29 to +9.00 | +0.62 | −0.35 | −3.95 |
| Pointer held, redraw | 521.73 | 519.15 | −4.89 | −13.62 to +6.45 | −7.57 | +0.41 | −3.15 |
| Space held, redraw | 521.89 | 523.58 | +1.23 | −6.91 to +11.51 | +5.18 | −1.97 | +1.67 |
| Pointer down and up | 24.10 | 22.89 | −1.28 | −1.78 to −1.08 | −1.57 | −1.24 | −1.39 |
| Space down and up | 0.54 | 0.58 | +0.02 | 0.00 to +0.09 | +0.03 | +0.01 | +0.04 |

All three redraw differences changed sign when the build order changed.
For pointer dispatch, corrected was faster in 23 of 24 pairs with one
tie. The paired median saving was about 0.015% of a 120 Hz frame.
For Space dispatch the increase of roughly 21 ns was small relative to
drawing. The complete two-draw pointer and Space cycles had paired
changes of −9.47 and +2.03 µs, with both middle halves spanning zero.

Paired changes in launch 95th percentile redraws were +13.73 µs
ordinary, −11.60 µs with pointer held and +12.40 µs with Space held.
The latter was higher in nine of twelve opposite-order blocks.
These tail differences merit a production-profile check. One session
cannot establish a bound on redraw cost.

Both builds delivered the intended current callback on every measured
held release. Outside timing, each launch withdrew primary click for
one draw while keeping auxiliary and drag. Stock fired on both invalid
releases in all 24 launches. Corrected fired on neither. All fresh
presses succeeded. Across main launches 1,536 parked-executor checks
produced zero renders. This checks deterministic quiescence only.

[Untimed sweep](../scripts/explorer/raw/binding-verified/check.jsonl) ·
[Pilot](../scripts/explorer/raw/binding-verified/pilot.jsonl) ·
[All launches](../scripts/explorer/raw/binding-verified/main.jsonl) ·
[Samples](../scripts/explorer/raw/binding-verified/samples.csv) ·
[Pairs](../scripts/explorer/raw/binding-verified/pairs.csv) ·
[Order check](../scripts/explorer/raw/binding-verified/balanced.csv) ·
[Summary](../scripts/explorer/raw/binding-verified/summary.csv)

## Validation and limits

The [host runs](../scripts/explorer/raw/binding-verified/timing.log)
used a Mac16,5 arm64 on macOS 27.0.1 with rustc 1.100.1. Timing began
after the prior guest session released its lease and ended before this
study resumed the guest. The macOS 27.2 guest took seven connection
retries during resume. No trial was discarded. The host compiler warned
about an unused backtrace dependency on both dense builds. The guest
verified its payload before compilation and again before cleanup.
The probe restored the pointer, kept the keyboard layout unchanged and
observed VoiceOver off before and after both runs. The session restored
the prior foreground application, removed the private directory,
suspended the guest and released the lease.

Seven offline checks passed in place and after isolated extraction.
The replay reconstructed all five CSVs byte for byte. It rejected
damaged guest and summary tables, a missing fresh receipt and an
incorrect prepaint count in disposable copies.
[Evidence hashes](../scripts/explorer/raw/binding-verified/checksums.sha256)

## What ran

The [build proof](../scripts/explorer/raw/binding-verified/proof.json)
compares the entire published GPUI 0.3.0 tree and both independently
patched copies with the [upstream suite hashes](../scripts/explorer/raw/binding-suite/inputs.json).
The correction is SHA-256
`2707497e476033801ce81320bffd5a6e6ea26198efed4d30b459e5a3464fe9e9`.
The source changes are confined to Div and its test module. No overlap
patch was added. The earlier focus-policy tree prepared by the shared
helper is unused. Fresh staging reproduced the scratch Moonframe sources,
the two workload directories and the Swift probe. The live executables
contain the expected Div source markers. The dense build logs tie each
private rlib to its test executable. Each launched process records its
executable hash.

The [staging adapter](../scripts/explorer/binding-verified/prepare.py)
uses the existing [Luau button](../scripts/explorer/binding-window/main.luau)
and scratch drag binding. During a disabled revision the control loses
its primary click binding but retains drag. The input worker only changes
bindings and draw revisions. The app increments its count on an old or
new message. The guest probe reads that counter, the last receipt, focus,
AX identity, bounds, availability and revision after each step. The probe
posts separate CGEvent edges and synthetic repeat flags. It does not
invoke AXPress. No drag crosses threshold. This is a functional test on
a virtual Mac, with no hardware repeat, VoiceOver or input-latency claim.

The first nine sequences match [binding-window](binding-window.md).
The supplemental sequences post Return up (key code 36) after Space down
and two observed revisions. They read the counter at `return_up` before
sending Space up, then read it again at `up`. This separates the
cross-key activation from the matching key's release. Both sequences end
with two ordinary presses just like the original trials. The logs record
the posted event and rendered state, without tracing AppKit internally.

The [dense workload](../scripts/explorer/binding-cost/dense.rs) and
[runner](../scripts/explorer/binding-cost/run.py) are unchanged from
[binding-cost](binding-cost.md). This uses optimized GPUI and harness
code with debug assertions off and the cached debug dependency graph
with test support. Live apps use the unoptimized dev profile, markdown
enabled, without default Moonframe features. The two live builds share
the same private Cargo target. The source trees match across workloads
even though the build profiles differ.

The dense comparison uses 24 pairs of fresh processes, stock A and
corrected B, ordered AB, BA, BA, AB in each four-pair group. Each mode
permutation occurs twice under each order. Each mode has six warmups
and 30 measured samples per launch. The ordinary mode has no input.
Pointer and Space hold across two forced draws. The view rebuilds
512 colored Divs per draw. A matching release must call only the latest
listener on the intended control. The comparison includes 4,320 measured
samples, 8,640 draws and 4,423,680 prepainted cells. The warmups, untimed
permutation sweep and two-pair pilot have separate records or flags.
The modality transition happens during priming, outside the timers.

The [shared report](../scripts/explorer/binding-cost/report.py) takes
the median and nearest-rank 95th percentile of 60 draw intervals per
mode per process. Dispatch sums both edges per sample. Cycle sums both
draws and the edges. Pair differences use the process summaries.
Quartiles use linear interpolation. The order check averages the two
differences in each neighboring pair of opposite orders and takes the
median of those 12 averages. Adjacent processes share machine conditions.
These are CPU intervals on one host. They exclude GPU presentation and
OS scheduling between events.

## Reproduce

To replay offline, keep this study, its raw directory and
`scripts/explorer/binding-cost/report.py` in their relative locations.
The Python standard library suffices. The extraction check runs a minimal
ZIP in isolation and damages only temporary copies.

```bash
p=scripts/explorer/binding-verified
check_binding() {
    local label=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$label" -- timeout 270 "$@"
}
check_binding replay python3 -IB "$p/replay.py" -v
check_binding extract python3 -IB "$p/extract.py"
```

For macOS arm64 rebuilds use the same checkout, locked local dependencies,
and the [gesture-bindings](gesture-bindings.md) clean cache with args.json,
artifacts.jsonl and their referenced outputs available. Set `cache` to that
directory. Set `debug` to a matching target/debug cache. This run cloned
the prior binding-window cache on APFS. Build in a fresh scratch folder.

```bash
set -e
work=$(mktemp -d)
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
mkdir -p "$work/live/project/target" "$work/dense"
check_binding clone cp -cR "$debug" "$work/live/project/target/"
check_binding prepare python3 -IB "$p/prepare.py" "$work"
guest="$work/scripts/explorer/binding-window"
dense="$work/scripts/explorer/binding-cost"
check_binding stage python3 -IB "$guest/stage.py" "$work/live" > "$work/stage.log"
for a in stock revised; do
    check_binding "$a-app" bash "$guest/build.sh" "$work/live" "$a" > "$work/live/build-$a.log" 2>&1
    for t in library tests; do
        check_binding "$a-$t" python3 -IB "$dense/build.py" "$cache" "$work/dense" "$a" "$t" \
            > "$work/dense/$a-$t.log" 2>&1
    done
done
check_binding payload python3 -IB "$guest/guest.py" "$work/live" > "$work/guest.log"
check_binding proof python3 -IB "$p/proof.py" "$work" "$cache" > "$work/proof.json"
```

Only proceed with an authorized exclusive turn on moonframe-cast.
The session helper expects a coordinator-created `perf.release` in
the parent of the fresh work directory and writes `native.release`
there on release. Use a private parent for each study. Run the cost
section with the guest suspended, before claiming it.

```bash
test -f "$work/../perf.release"
for phase in check pilot main; do
    echo "$(date) $phase" >> "$work/timing.log"
    check_binding "$phase" python3 -IB "$dense/run.py" "$work/dense" "$phase" > "$work/$phase.jsonl"
done
echo "$(date) dense finished" >> "$work/timing.log"
check_binding start python3 -IB "$p/session.py" "$work" start
check_binding deploy python3 -IB "$p/session.py" "$work" deploy
check_binding trials python3 -IB "$p/session.py" "$work" trials
check_binding finish python3 -IB "$p/session.py" "$work" finish
```

After a guest failure retain the output and use the finish step for an
active claim. It restores the guest foreground application and cursor,
rechecks the manifest, removes the staged files and private directory,
suspends the guest and releases the claim. Export only in a separate
checkout copy with an empty raw/binding-verified directory. The collector
refuses to replace an existing study.

```bash
check_binding collect python3 -IB "$p/collect.py" "$work"
check_binding verify python3 -IB "$p/replay.py" -v
```
