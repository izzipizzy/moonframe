# When disabling motion still drew another 20 frames

The [Metal study](reader-submit.md) logged 1,926 Rune commits and 234 GPUI
commits on the same click schedule. A count over whole sessions mixes
launch, input, motion and idle time. We kept the observer, changed one
Luau setting and added a long pause after the last verified color change.

## What changed

At `animation_speed = 0`, Moonframe already scaled explicit transitions
to zero. A row with no transition still inherited Rune's spring. In the
[regression](../scripts/explorer/raw/reader-instant/motion.rs), clicking a
magenta row changed four targets to green. The row with default motion
[was still pink](../scripts/explorer/raw/reader-instant/before.log) on
the first frame and the window indicated ongoing work on 26 of 60 steps.
The [change](../scripts/explorer/raw/reader-instant/instant.patch)
uses the stylesheet setting at the window root to turn off implicit
changes and token springs. [All four fills](../scripts/explorer/raw/reader-instant/after.log)
now land on the first frame with zero active steps. Positive speeds take
the previous path. This only addresses the off switch. It makes no new
promise about scaling implicit springs at intermediate speeds.

## Two consecutive guest sessions

Each cell sums four fresh windows on macOS 27.2, VirtualMac2,1. Each
window received 27 alternating clicks. The first three settled the
fixture. Between counts cover 24 intervals per window, from the color
witness of the preceding click until the next warm post. Final counts
start at the last witness and end at the stop request after at least
1.2 seconds. Counts include all probed drawable commits strictly inside
each interval. They exclude the submissions that produced the observed
colors. A commit says nothing about physical presentation or energy use.

| Renderer | Speed | Between, before → after | Final, before → after |
| --- | ---: | ---: | ---: |
| GPUI | 0 | 0 → 0 | 0 → 0 |
| GPUI | 1 | 0 → 0 | 0 → 0 |
| Rune | 0 | 685 → 186 | 83 → 8 |
| Rune | 1 | 677 → 655 | 83 → 80 |

With motion disabled, the [four Rune windows](../scripts/explorer/figures/instant.svg)
went from 20, 21, 21 and 21 final submissions to two each, a 90.4%
reduction for this interval. The latest fell from 346.4 to 44.2 ms.
No window in either session submitted after 500 ms. The real window
still did work beyond what the headless regression predicted. Trace the
remaining two submissions to their wake sources before changing scheduling.

The [first session](../scripts/explorer/raw/reader-motion/samples.csv)
used the original instrumented binaries. The [repeat](../scripts/explorer/raw/reader-instant/samples.csv)
replaced only the Rune executable. In each session, launches 1, 2, 7 and
8 used speed 1, the rest speed 0. The host and the first reader alternated
according to the [submission protocol](reader-submit.md). A separate
two-window pilot preceded each session. The builds ran in fixed order.
Motion on and the unchanged GPUI binary are controls. The result describes
this guest and this scene. Recheck it in release builds on hardware.

## Missing records

All 864 measured clicks produced the expected color. In the first
session the pilot failed the initial requirement for a decoded stripe.
Rune had no usable stripe joins in that session. Keep the pilot and
report tag coverage separately. Counting submissions between two known
Mach timestamps needs no attribution to an individual reader.

In the repeat, Rune launch 8 lost the reader log for click 14. The
strict timeline check rejected it. The [interval verifier](../scripts/explorer/reader-motion/verify.py)
checks the click order, colors, timestamps, available traces and Metal
events for that window and leaves its entire linked column blank.
A zero in that column records a checked but unmatched observation.
No timing was inferred for the absent trace. The original study's
432 linked clicks remain a separate sample.

## Reproduction

Run the two Rust tests with the real stylesheet and headless Rune window.
The second command regenerates the interval counts from the frozen logs.

```sh
cargo test --locked -p moonframe-rune --lib tests::motion:: -- --nocapture --test-threads=1
python3 -IB scripts/explorer/reader-motion/verify.py
```

For a new run use the 12-bit payload from [reader-submit](reader-submit.md).
Prepare the Rune binary in a disposable directory using
[stage.py](../scripts/explorer/reader-display/stage.py) and
[build.sh](../scripts/explorer/reader-display/build.sh), with the core
optimized at level 3 in the dev profile. Keep the [build digest](../scripts/explorer/raw/reader-instant/build.log).
Run [the motion driver builder](../scripts/explorer/reader-motion/stage.py)
with the original hosts.tar and a fresh directory, then repeat with the
replacement Rune path as a third argument. Save the payload and host
logs for each. Run start, deploy, pilot, first, second and finish via
[guest_submit.py](../scripts/explorer/reader-submit/guest_submit.py)
on an exclusive guest. Preserve the original traces and manifests even
when the pilot or the offline join fails.
