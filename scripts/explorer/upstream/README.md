# Observing a frame without scheduling one

## GPUI proposal

**Proposed title**  Observe the next platform draw without requesting a frame

A host profiling an interaction needs to observe when GPUI returns from
the platform draw for a scene. Registering `on_next_frame` creates new
frame demand and observes a different point in the pipeline. That changes
the workload being timed. The existing profiler aggregates presentations.

[gpui-next-present.patch](gpui-next-present.patch) adds
`Window::on_next_present` to [window.rs](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/src/window.rs).
One-shot callbacks run in registration order after platform draw returns
and the pending flag clears. No invalidation or platform wake. Registration
costs one boxed closure for a capturing callback, plus vector storage.
An idle window holds pending callbacks until presentation or teardown.
Keep callbacks small, avoid capturing application state, and avoid
registering an unbounded stream while a window is hidden. A draw may
return without a drawable. There is no guarantee of GPU completion or
visible content. Consider the name `after_next_draw` during review.

The test registers two callbacks, verifies unchanged wake count, then
checks that two presentations result in one delivery each. It passed
against published 0.3.0 with its two upstream font fixtures. The patch
also applied in a dry run to upstream window.rs at
`bcf01c850af39599443207298e9d4623d6863056`. That revision was not built.
The VM integration used the published package and a local Cargo paths
override. [moonframe-probe.patch](moonframe-probe.patch) contains only
the optional Moonframe caller. The default build has no dependency on
either patch. Neither patch was submitted.

In disposable source copies, with MF the Moonframe root and GP the GPUI
root at the published revision, run

```sh
cd "$GP"
patch -p1 < "$MF/scripts/explorer/upstream/gpui-next-present.patch"
cargo test -p gpui --lib --features test-support test_next_present_is_passive_and_fires_once
cd "$MF"
patch -p1 < scripts/explorer/upstream/moonframe-probe.patch
printf 'paths = ["%s/crates/gpui"]\n' "$GP" > /tmp/gpui-observer.toml
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo \
  --config scripts/explorer/perf.toml --config /tmp/gpui-observer.toml \
  build --locked -p moonframe-app --no-default-features --features gpui,capture,alacritty,docs
```

For a Cargo paths override prefer the published gpui-0.3.0 source
copied under GP/crates/gpui. It has normalized dependency versions.
For standalone unit tests use its manifest path and include GP/assets/fonts
with ibm-plex-sans/IBMPlexSans-Regular.ttf and lilex/Lilex-Regular.ttf.
The [original VM results](../raw/gpui-submitted.csv) demonstrate the
measurement, with no claim of a performance gain from the patch.

## Rune decision

At [the pinned revision](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/frame/encoded.rs),
`App::on_frame_encoded` already provides a passive observation point.
Moonframe installs it only with the trace target enabled and records
a timestamp in the callback for Drawn frames. The callback time can
differ from `FrameEncoded::at()`. See [the observations](../raw/rune-submitted.csv).

The large viewport came from omitting shrink on a Moonframe list. The
dispatch wait came from using a [pre-input poll](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/runtime/frame.rs)
to hand off work that became ready during input. Changing global flex
defaults or poll order would change unrelated applications. Keep both
fixes local. A future Rune proposal needs a minimal example showing
a delay independent of Moonframe's adapter on physical hardware.

## Correlating a worker with a draw

For the [two-window campaign](../../../plans/window-attribution.md), apply
`window-attribution.patch` to Moonframe **instead of** `moonframe-probe.patch`.
Use the same optional GPUI patch and paths override above. Rune already
provides `on_frame_drawn` on the main runtime. No Rune fork is needed.
Both probes record the traced Explorer input and logical row count at
build, then log them at the host callback. Rune can draw the same built
view repeatedly. GPUI can run queued observers at the next platform draw.
The join checks matching expanded draws against an independent screen
sample. This is a diagnostic fixture for one primary window per host.

## Rune proposal for observing time before poll

The [next experiment](../../../plans/host-latency.md#looking-inside-rune)
found most of the publication delay before main poll entry. Rune's
existing frame hooks tell us what was submitted. For this narrower
question [rune-frame-start.patch](rune-frame-start.patch) adds timing
to the existing desktop `FrameEncoded` report. The hook sees the latest
app event, the number of app wakes and pacing deferrals since the last
report, and the final draw attempt's entry and first drawable acquisition.
Counts reset on every outcome. It reads clocks only with the encoded hook
installed. It schedules no work. A window's app event may be unrelated to
the provider under study. This diagnostic proposal has not been submitted.

Apply to a disposable copy of Rune at the pinned a8ca769b revision.
In a disposable Moonframe copy, first apply window-attribution.patch
as above, then [rune-start-probe.patch](rune-start-probe.patch). Use the
second patch only for this additional run. Neither is in the default
build. From the Moonframe root with RUNE pointing to the Rune copy:

```sh
set -e
patch -d "$RUNE" -p1 < scripts/explorer/upstream/rune-frame-start.patch
(cd "$RUNE" && cargo +1.100.1 test --locked -p rune --lib --no-default-features -- frame::encoded::tests)
patch -p1 < scripts/explorer/upstream/rune-start-probe.patch
printf 'paths = ["%s/crates/rune"]\n' "$RUNE" > "$RUNE/probe.toml"
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo \
  --config scripts/explorer/perf.toml --config "$RUNE/probe.toml" \
  build --locked -p moonframe-app --no-default-features --features rune
```

The temporary Cargo paths override produced a warning about procwatch's
path identity. We used the same pinned source, no manifest changes and
a locked build. Keep this as a local experiment. Run the two-window
fixture, changing only Rune, logging with `moonframe::interaction=trace`.
Collect six Rune cycles as rune-early-a.txt, restart the worker and
collect six as rune-early-b.txt. Save structured events with at_us in
rune-early.log. Our archive keeps just the opening intervals. The parser
also accepts the complete log. Check the exit status of both probes.

```sh
python3 -B scripts/explorer/latency.py scripts/explorer/raw/latency --frame-starts
```

## Input scheduling and accessible controls

The [follow-up decisions](input-and-press.md) cover the standalone GPUI
custom-control patch and a Rune input experiment that keeps the existing
presentation schedule.
