# thumbbench: thumbnail engine, serial vs parallel

Drives the real `moonframe_fs::thumbs::Engine` (`crates/moonframe-fs/examples/thumbbench.rs`).

```
just thumbbench compare            # numbers: balanced serial/parallel/parallel/serial, fresh cache each
just thumbbench live               # both engines drawn side by side, for the eye
just thumbbench replay             # redraw the last compare's recorded timings
```
Options pass through: `--count N` (fixture size), `--workers N`, `--size 256`,
`--viewport 48`, `--screens 10`, `--step-ms 120`, `--rounds 2`, `--out DIR`.

## Recorded Cabinet run

```sh
just thumbbench compare --count 256 --workers 4 --viewport 24 --screens 3 --step-ms 900 --rounds 4
just thumbbench replay --trace scripts/thumbbench/results/trace.jsonl
```

Apple M4 Max, release build, seed 1, 40 JPEG bases reused across 256 files.
Four runs per mode in ABBA order, fresh thumbnail caches but no OS cache flush.
The script shows 96 distinct paths and requests up to 48 more for overscan. [Per-viewport CSV](results/epochs.csv)
· [event trace](results/trace.jsonl).

| Engine metric | 1 worker | 4 workers |
|---|---:|---:|
| First ready on open, median | 58.0 ms | 12.7 ms |
| Mean coverage after 250 ms, open + forward scroll | 21.3% | 30.2% |
| Open + forward viewports fully ready within 900 ms | 0/16 | 2/16 |

Parallelism helped first results but did **not** keep up. Reverse scrolling
reuses earlier results; including those warm hits gives a misleading 0 ms
median among completed viewports. A later visit never counts toward an earlier
viewport's deadline. The last viewport is observed only until the run ends.
Throughput includes scripted waits and is not peak decoder throughput.

## What is measured

Script: open at the top, ten screens forward, reverse ten screens, settle. Each
viewport is an epoch with a denominator frozen when `Engine::replace` is called
(visible items first, then two screens of overscan in the scroll direction).

For each epoch: time to first, 50%, 90%, 100% of the visible items reported by
`Engine::ready()` whose output file exists and is non-empty, and coverage at
50/100/250/500 ms, limited to the time that viewport was current. Items never
ready count as uncovered; an epoch with unready items is "incomplete" and has
no p100. `warm` counts items already ready when the epoch began (cache or earlier overscan).

**This is engine-ready latency: decode + resize + cache write, seen through the
notify callback (a few ms of polling granularity).** It is not presentation: no
pixel reaches a display here, and a ratio between worker counts is not a UI or
Finder speedup. Presentation, upload and first draw need the app's foreground
replay (plan phase 4), still to be added.

`live` runs both engines at once so they fight for the CPU: visual only.
`replay` re-renders `trace.jsonl` with the recorded timings and decodes nothing.

## Fixture

`fixture.py` builds seeded synthetic JPEGs (no personal paths) with `sips` or
ImageMagick, 40 distinct bases of mixed dimensions (4032x3024 portrait and
landscape, 1080p, 6000x4000) copied under unique names; `manifest.json` holds
sha256, dimensions, codec and orientation, and the manifest hash is printed.
Identical bytes under different names means decode work is real but the OS file
cache and a content-keyed cache would both flatter it: raise `--bases` to widen it.
Orientation is always 1 in this fixture.

## Outputs (`target/thumbbench/`)

`epochs.csv` (per run and epoch), `trace.jsonl` (demand and ready events), and a
printed median summary across rounds. Publish hardware, OS, build flags and the
revision beside them. Not recorded yet: peak memory, bytes read, CPU time,
canceled and discarded work, idle wakes.
