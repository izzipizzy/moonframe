# Following one click through a Metal drawable

16 December 2026 · [Per-click links](../scripts/explorer/frame-submit/links.csv) ·
[Distributions](../scripts/explorer/frame-submit/summary.csv) ·
[Raw captures](../scripts/explorer/raw/frame-submit/) ·
[Offline replay](../scripts/explorer/frame-submit/report.py)

**All 12 tagged clicks linked the first changed patch to a specific
Metal commit.** Six launches per renderer used the same release binaries
as [frame delivery](frame-delivery.md). The command buffer that presented
a drawable also wrote its unique identifier into the drawable, outside
the click patch. The first changed ScreenCaptureKit sample contained that
identifier and the changed color in the same image.

**The guest supplied no usable Metal presentation times.** We observed
the request, commit, drawable `present` call, completion callback and
captured pixels. The time of actual scanout remains unknown.

## Timings

Medians in milliseconds after the observer started posting the mouse
events. All columns refer to the drawable in the first changed sample.
An empty Metal boundary in the control means the probe was disabled.

| Build | Shell send | Present request | Commit | Drawable present call | Completion callback | Capture callback | Display label |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Rune tagged | 24.17 | 24.52 | 24.59 | 24.69 | 26.48 | 37.15 | 49.91 |
| GPUI tagged | 12.02 | 12.70 | 12.77 | 12.92 | 13.50 | 29.39 | 42.20 |
| Rune control | 32.93 | – | – | – | – | 45.34 | 58.12 |
| GPUI control | 12.88 | – | – | – | – | 35.48 | 48.33 |

Subtract GPUI from Rune in the same block before taking the median.
The linked commit was 9.93 ms later on Rune (four of six pairs). The
interval from commit to the capture callback was shorter on Rune in all
six pairs (median difference −5.07 ms). The paired difference from click
to first changed display label was +4.13 ms, ranging from −12.44 to
+27.28 ms. The controls gave +7.97 ms. Differences of separate medians
can differ from the median paired difference.

The interval **from shell send to the linked commit** was 0.31–0.62 ms
on Rune and 0.61–0.79 ms on GPUI. Most of the pre-commit interval
preceded the Luau message. On Rune the first
[`submitted` trace](../crates/moonframe-rune/src/launch.rs#L390)
following shell settle came 16–33.5 µs after entering the underlying
Metal commit. This is a timing cross-check on this fixture. The stripe
establishes the drawable identity independently.

The [observer](../scripts/explorer/frame-submit/submit.py) entered the
changed sample callback 9.64–13.49 ms **before** its display label across
the 24 launches. The label and sample PTS agree to the microsecond.
The callback timestamp measures when the observer received the buffer.
The display label is stream metadata. Neither identifies physical
presentation.

## What the tag proves

The [process-local probe](../scripts/explorer/frame-submit/Submit.m)
assigns a sequence at `CAMetalLayer.nextDrawable`. The texture and
drawable carry that number. At commit the probe appends a 192 × 16
physical-pixel buffer copy to the drawable texture. Eight pixels encode
each bit of a fixed prefix, the sequence and its complement. The stripe
begins 128 physical pixels to the right of the texture center. The 85
sample points for the click remain separate.

For example, Rune block 0 changed from stripe 5 to 6 in capture callback
20 of PID 25929. Stripe 6 identified Metal drawable ID 5. Relative to
posting, the shell send was at 33.255 ms, commit at 33.621 ms and
drawable present call at 33.716 ms. Completion was observed at 35.695 ms.
The changed buffer reached the observer at 45.202 ms with display label
57.463 ms. No timing proximity rule was needed to pick a command buffer.

Of 570 retained samples in tagged processes, 564 carried readable codes.
The six misses were initial references. Every first change and its
preceding unchanged sample had distinct valid codes. The capture saw
181 distinct drawable acquisitions out of 194. Absence from this sample
set does not establish that a drawable was dropped. No code decoded in
571 control samples. Replay verifies process and sequence, complement,
pixel bounds, chronology, a single corresponding commit, command-buffer
completion and the prior study's clock and color checks.

No presented handler ran for the 12 linked first changes during the main
traces. The 18 handlers observed for other drawables all reported zero
`presentedTime`. One pilot first-change handler did run and reported zero
as well. [Two extra trials](../scripts/explorer/raw/frame-submit/linger.jsonl)
kept each app alive for two seconds after the settled trace. Neither
returned a handler for its changed drawable. Preserve missing and zero
values separately. A future run on a dedicated physical Mac with valid
nonzero Metal timestamps could close that gap.

## Limits and controls

The synthetic Luau window and AppKit receipt tracing were identical.
Both conditions decode the stripe and read the same screen region.
Only the tagged condition loads the additional Metal probe, disables
framebuffer-only mode for the layer, attaches callbacks and writes the
stripe. The work added between the commit hook's entry and forwarding
commit took 33–87 µs for linked commands. This interval omits other probe
costs and possible GPU effects. Relative to controls, tagged display
labels arrived a median 8.20 ms earlier on Rune and 6.41 ms earlier on
GPUI. Scheduling and observer effects prevent a fixed overhead correction.

Two pilots preceded six matched four-process blocks. Each pair ran in
both orders three times. The two longer holds remain separate. All 28
launches are retained. The paired [host log](../scripts/explorer/raw/frame-submit/paired-load.jsonl)
spans 35.57 s on 16 logical CPUs. Aggregate busy ticks were 40.9% and
one-minute load ranged from 9.04 to 10.46. The widest request/trace
clock bracket was 89 µs, the largest offset drift 40 µs and the maximum
discrepancy at AppKit receipt 1 µs. Six pairs give little tail precision.

The measured observer used a fixed 1280 × 720 guest capture. A defensive
bounds check was added afterward before advancing the decoder pointer.
The [guest hashes](../scripts/explorer/raw/frame-submit/guest.sha256)
retain the measured version. The host manifest covers the guarded driver.
Offline reconstruction checks that removing only this line reproduces the
two measured source hashes. The guarded observer passed Swift typechecking.

## Reproduction

Replay from the checkout or extracted benchmark kit with Python.
The default CSV reports durations in µs. In the links CSV, handler and
display timestamps are absolute guest monotonic values, while the
duration columns use posting as the origin unless named as intervals.
See [record fields and run notes](../scripts/explorer/raw/frame-submit/notes.txt).

```sh
s=scripts/explorer/frame-submit
python3 -IB "$s/report.py"
python3 -IB "$s/report.py" --links
python3 -IB "$s/report.py" --coverage
python3 -IB "$s/report.py" --load
python3 -B "$s/test_report.py" -v
```

For new captures, stage the pinned release binaries and the prior
observer inputs, then copy to a fresh directory in the authorized VM.

```sh
python3 -B scripts/explorer/frame-delivery/stage.py target/submit-stage --binaries target/memory16
cp "$s"/{submit.py,Submit.m,linger.py} target/submit-stage/
```

Compile only in that private guest directory using the same tools.

```sh
clang -Wall -Wextra -Werror -O2 -dynamiclib -framework AppKit -framework QuartzCore Receipt.m -o Receipt.dylib
python3 -B frames.py stage
clang -O2 -fobjc-arc -Wall -Wextra -Werror -dynamiclib -framework Metal -framework QuartzCore -framework Foundation Submit.m -o Submit.dylib
python3 -B submit.py stage
swiftc -O -D PIXEL -parse-as-library strip.swift stamps.swift -o pixel
```

On the host, GUEST is that guest path and OUT is a fresh local output
directory. These commands omit the Sheprd rail and timeout 270 wrappers.
Afterward copy the three guest JSONL files to OUT and check their hashes
against fresh manifests before cleanup.

```sh
S=/Applications/Sheprd.app/Contents/MacOS/sheprd
batch() {
  python3 -B scripts/explorer/frame-delivery/load.py "$OUT/$1-load.jsonl" \
    "$S" machine exec moonframe-cast --timeout 190 --cwd "$GUEST" -- \
    /bin/bash -ec "set -o noclobber; $2 > $1.jsonl"
}
batch pilot 'python3 -B submit.py -1'
batch paired 'python3 -B submit.py 0 1 2 3 4 5'
batch linger 'python3 -B linger.py'
```

In the guest, record all inputs and outputs. Fresh runs use the guarded
decoder, so expect different driver, generated Swift and binary digests.

```sh
shasum -a 256 gpui-parallel rune-parallel app/main.luau run.py run_native.py measure.py first.swift trace.swift dispatch.py Receipt.m delivery.py Receipt.dylib frames.py trial.py observe.swift stamps.swift Submit.m submit.py Submit.dylib strip.swift capture.py pixel pilot.jsonl paired.jsonl > guest.sha256
shasum -a 256 linger.py long_trial.py linger.jsonl > linger.sha256
shasum -a 256 -c guest.sha256
shasum -a 256 -c linger.sha256
```
