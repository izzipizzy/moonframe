# Visible rows benchmark

[Rune and GPUI benchmark archive](../../plans/renderer-benchmarks.md) · [Chart data](tables/comparisons.csv)

Use a disposable single-display macOS VM. This probe posts real clicks
and samples screen pixels. Give the runner Screen Recording and
Accessibility permission there. Keep the machine otherwise idle.

## Build

From the repository root on a compatible Mac, create an isolated folder.
Keep the two binaries next to the same minimal app. The profile selects
optimization level 3 for the relevant workspace crates and keeps the
repository's level 2 for dependencies. It retains debug assertions.

```sh
bench=$(mktemp -d)
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
for features in rune gpui,capture,alacritty,docs
do
  cargo --config scripts/explorer/perf.toml build --locked -p moonframe-app \
    --no-default-features --features "$features" || exit 1
  cp target/debug/moonframe "$bench/${features%%,*}"
done
mkdir -p "$bench/app/components" "$bench/app/mods" "$bench/app/providers"
cp scripts/explorer/main.luau "$bench/app/"
cp app/components/file-icon.luau "$bench/app/components/"
cp -R app/mods/explorer "$bench/app/mods/"
cp -R app/providers/files "$bench/app/providers/"
cp scripts/explorer/visible.swift "$bench/"
```

## Run

Transfer that folder to the VM. In the VM, from inside the folder,
compile the probe, prepare the dataset once and open the parent.

```sh
swiftc visible.swift -o visible -parse-as-library
mkdir -p Dataset/Entries
for ((i=0; i<10000; i++))
do
  printf -v path 'Dataset/Entries/sample-%05d.txt' "$i"
  touch "$path"
done
open Dataset
```

Use Finder's list view with Entries collapsed, sorted by name. Launch
each host in turn from that same directory with the other host closed.
Use a background terminal or a remote shell to avoid covering the app.

```sh
export MOONFRAME_FILES="$PWD/Dataset"
XDG_STATE_HOME="$PWD/rune-state" ./rune --no-user
XDG_STATE_HOME="$PWD/gpui-state" ./gpui --no-user
```

Verify that the target window is frontmost, with the folder closed. Set
coordinates in display points from the top left. Use the disclosure
triangle and a blank rectangle where the second through fifth child
names will appear. Exclude the disclosure row, icons, borders and cursor.
Check coordinates afresh on each system. For a 1280 × 720 point display
at 2× scale, our three separate commands were

```sh
./visible 375 149 430 184 110 90 11  # Finder
./visible 296 190 350 234 110 90 11  # GPUI
./visible 296 136 350 180 110 90 11  # Rune
```

Each printed sample is the first complete frame with ink in the rectangle,
timed from posting the press. Discard the first sample of each series.
The probe also closes the folder and waits for the rectangle to clear.
A timeout invalidates the series. Inspect the region and check permissions.
Repeat with the hosts in reverse order. Keep raw samples, exact builds,
display scale and metadata differences with any reported results.

## Trace a click

Use the same VM, app and coordinates as above. Start one app at a time
with the interaction target enabled. Capture the probe from a separate
remote shell. Check the exit status of both the probe and the join.
Keep logs local. They contain mod, host topic and provider identifiers.

```sh
RUST_LOG=moonframe::interaction=trace XDG_STATE_HOME="$PWD/rune-state" \
  MOONFRAME_FILES="$PWD/Dataset" ./rune --no-user >rune.log 2>&1
# In another remote shell in the same folder
./visible 296 136 350 180 110 90 11 >clicks.log
# Back at the repository root with copies of both logs
uv --no-config run --no-project python -B scripts/explorer/stages.py \
  --submitted rune clicks.log rune.log >run.csv
```

For stock GPUI use its coordinates and pass `gpui` without `--submitted`.
The [optional patch](upstream/README.md) enables that column on GPUI.
Run the headline comparison with RUST_LOG unset. Do not mix instrumented
and uninstrumented samples. Each printed number starts at one, while
the stored CSV starts at zero. Store times in microseconds by multiplying
the reported milliseconds by 1,000. The earlier `expansion-ms.csv` uses ms.

`stages.py` requires the isolated explorer → files interaction. It checks
stage order, rejects duplicate work in that sequence, chooses the first
build after apply and, on request, the first observed submission after
that build. It cannot disambiguate concurrent inputs, another window,
or unrelated builds. Use the same machine for both clocks. The offsets
join wall timestamps to a monotonic probe duration and assume no clock
step during a sample. Check for 11 complete rows per batch, even if the
probe failed after printing some samples.

### Rebuild the comparison

Use disposable copies of the measured source. Build each as above.
The two control patches reverse individual Moonframe changes. Apply
them from the repository root with `patch -p1 < FILE` only in a copy.

| Binary label | Source | CSV stem |
| --- | --- | --- |
| RuneTrace | Both `controls/before-*.patch` files applied | rune-before |
| RuneBound | Only `controls/before-dispatch.patch` | rune-viewport |
| RuneFast | Both fixes | rune-both |
| GpuiTrace | Stock GPUI | gpui |
| RuneSubmit | Both fixes and frame reports | rune-submitted |
| GpuiSubmit | Optional observer and caller | gpui-submitted |

The first three Rune builds predate the frame observer in launch.rs.
For an exact source comparison remove its conditional registration in
those copies. With tracing disabled the observer is never installed.
Binary labels identify artifacts in [builds.sha256](raw/builds.sha256).
The first, third and fourth binaries ran again with tracing off in that
order, then in reverse. Those two series are [visible.csv](raw/visible.csv).

## Reproduce the core benchmark and tables

```sh
cargo run --locked --release -p moonframe-core --example inbox_bench > /tmp/inbox.csv
uv --no-config run --no-project python -B scripts/explorer/report.py
```

The benchmark publishes native virtual topics into the real workspace,
checks selection and requests the final window. It excludes rendering
and display. The reporting script reads the recorded CSVs beside this
file and prints [the tables](../../plans/interaction-measurements.md).
Keep new samples separately until their build, settings and run order
are documented. See [the postmortem](../../plans/interaction-postmortem.md).

## Competing inputs and offline replay

The race uses three edits, a real native provider, and 128 empty files
in a temporary folder that is removed before the command exits. No
display, user folder or access to the original directory is required.

```sh
just explorer race > /tmp/filters.json
just explorer trace /tmp/filters.json
just explorer replay /tmp/filters.json
just explorer replay scripts/explorer/raw/filter-race.json
cargo run --locked --release -p moonframe-docs --example explorer -- race-bench > /tmp/race.csv
```

The v2 race fixture replaces root and working-directory paths and contains
only manufactured names. It checks a source fingerprint and limits the
pretty-printed record to 64 KiB. The check is on the decoded record. The
CLI still reads the input file before validation. Treat recordings as
local, trusted data. The v1 isolate command records real paths and has
different limits. Do not share those captures without reviewing them.

[full-replay.patch](controls/full-replay.patch) recreates the original
workspace setup for this scenario. In a disposable copy run
`patch -p1 < scripts/explorer/controls/full-replay.patch`, build the release
example and save its executable separately. Run the two binaries in the
order full, isolated, isolated, full with `race-bench`. Each batch creates
a fixture and verifies offline replay 31 times. Keep the first row in
the CSV but omit it from the summary. Also replay the full capture with
the isolated binary and vice versa. Compare both final answers.

For live development on a desktop host set
`RUST_LOG=moonframe::interaction=trace,moonframe::lists=trace`. Provider
records include a request number and a generation scoped to the worker.
The list target reports owner and list identifiers, item count, viewport
height, zero-based half-open shown and built ranges, and whether all
requested visible rows are available. GPUI uses a provisional height
before first layout. Rune reports after layout during refill. Both describe
logical ranges, not a scanout. Keep these logs private. No agent endpoint
or filesystem listener is started by enabling either target.

See [the race journal](../../plans/revision-replay.md) for limitations,
the meaning of the two counters and how to interpret the measurements.

## Two-inbox replay

From the repository root, run the offline proof against the checked-in
fixture. Capture uses the full component catalogue. Replay restores only
the components observed in the two Luau states. Both run real native
workers against synthetic data and intercept outgoing open requests.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo build --locked --release -p moonframe-docs --example inbox
bin=target/release/examples/inbox
"$bin" replay scripts/explorer/raw/two-inbox.json
"$bin" capture > /tmp/two-inbox.json
"$bin" replay /tmp/two-inbox.json
"$bin" bench scripts/explorer/raw/two-inbox.json > /tmp/two-inbox.csv
cargo test --locked -p moonframe-docs --example inbox
cargo test --locked -p moonframe-core loaded_components_follow_each_vm
```

The benchmark runs full, isolated, isolated, full and retains sample zero
of each batch. The report command above summarizes the checked-in CSV.
Keep new runs separate. A changed Luau digest is a replay failure. Review
the source and observation differences before replacing a fixture.
[The journal](../../plans/two-inbox-replay.md) explains the 32 KiB limit,
the logical viewport, the two timing intervals and remaining host work.

## Native inboxes and shared attribution

See the [follow-up](../../plans/native-inbox-attribution.md) and the
[GPUI](../../plans/gpui-inbox-host.md) and [Rune](../../plans/rune-inbox-host.md)
test commands. The paint log keeps the first matching scene per synthetic
revision and owner. Window IDs, worker IDs and frame numbers are run-local.

For the CPU control, build the inbox example as above at `350b4fab` and
again with the shared anchors. Save each executable in the same temporary
directory as `before` and `after`. Set `dir` to that directory. Run from
the repository root with the same fixture for both builds.

```sh
set -e
for build in before after; do
    "$dir/$build" replay scripts/explorer/raw/two-inbox.json > "$dir/$build.json"
done
cmp "$dir/before.json" "$dir/after.json"
for run in before-a after-a after-b before-b; do
    "$dir/${run%-*}" bench scripts/explorer/raw/two-inbox.json > "$dir/$run.csv"
done
{
    echo 'run,batch,mode,sample,apply_pair_us,replay_us'
    for run in before-a after-a after-b before-b; do
        tail -n +2 "$dir/$run.csv" | sed "s/^/$run,/"
    done
} > "$dir/host-attribution.csv"
```

The report reads the archived CSV under `raw/`. Each build runs twice.
Each invocation includes four batches of 31 observations, one warmup per
batch. The timing covers shared workspace work with the two real workers.
Neither renderer runs inside the CPU benchmark.

## Two visible windows and a provider restart

Read the [experiment journal](../../plans/window-attribution.md). Regenerate
both datasets and the summary from the repository root with Python 3.

```sh
python3 -B scripts/explorer/windows.py scripts/explorer/raw/windows >controls.csv
python3 -B scripts/explorer/windows.py scripts/explorer/raw/windows --trace >joined.csv
python3 -B -m unittest discover -s scripts/explorer -p test_windows.py
python3 -B scripts/explorer/report.py >report.md
cmp report.md plans/interaction-measurements.md
```

The [archive](raw/windows) includes SHA-256 hashes of the six guest
binaries and probe source. GP and Rune identify the host. Base and Fixed
are controls. Probe adds the [optional adapter](upstream/README.md#correlating-a-worker-with-a-draw)
to Fixed. Use the Build section above with the same GPUI paths override
for all three builds. Guest was macOS 27.2 (26B123), four vCPUs and 8 GiB
on an M4 Max, with a single 1280 × 720 point display at 2×.

1. Make two independent copies of the minimal app, under `gpui/app`
   and `rune/app`, setting width to 640 and height to 550. Use one
   absolute `MOONFRAME_FILES` path to the prepared Dataset. Start both
   hosts with `--no-user` in their respective directories. Use a fresh
   `XDG_STATE_HOME` per build. For controls keep binaries beside each
   app and set `RUST_LOG=warn`. For traces place both binaries under a
   separate `bin/` with no adjacent app, run from the same working
   directories and use `RUST_LOG=moonframe::interaction=trace`. Redirect
   stdout and stderr to separate host logs. Disable ANSI or strip escape
   codes before parsing. The archive keeps every line containing
   `at_us=` with the log prefix removed.
2. Position GPUI at (0,68), Rune at (640,68). Verify alignment and start
   closed. Activate the target by clicking its title bar, wait 0.7 s,
   then run its line below. Run one probe at a time and check exit status.
   The last two arguments locate the other window's blank child rows.
   Coordinates are in points. Recalibrate them for other setups.
3. For controls run six cycles per host per batch, using the journal's
   order and naming batches before-a, after-a, after-b and before-b.
   For traces use four cycles each, first GPUI then Rune. Before each
   host's second batch append a comment to its own provider manifest,
   e.g. `printf '\n# new worker\n' >>gpui/app/providers/files/provider.toml`.
   Wait two seconds and verify a new worker started. Keep both processes
   alive throughout the traced run.

```sh
./visible 16 208 70 251 110 90 "$cycles" 710 221 >"gpui-$batch.txt"
./visible 656 177 710 221 110 90 "$cycles" 70 251 >"rune-$batch.txt"
```

Each pair row holds a one-based index, posted wall time, posted uptime,
display time, presentation timestamp (all in microseconds), then target
and peer fractions. The join reads gpui.log and rune.log with first and
second batches. Its stage columns are microseconds since posting. Sample
zero in the CSV is the warmup for that batch.

## Separating wake, delivery and build

The [host timing journal](../../plans/host-latency.md) uses three different
experiments. Keep the comparators, units and warmups separate.

* Run the [release example](../../plans/inbox-stages.md) for the shared
  workspace. The new `stages` command reports nanoseconds per stage.
* For the physical Mac test, time the existing headless inbox races. Use
  a copy of e71c10ef as the common fixture. Apply
  [inbox-timing.patch](controls/inbox-timing.patch) to that copy. For
  Current, replace only the three runtime files listed below, leaving
  the benchmark driver identical. Both runs use the repository's locked
  GPUI and Rune versions. No optional draw patch for this test.
* Repeat the VM experiment above with Base e71c10ef, Current with the
  three runtime files updated, then Probe with window-attribution.patch
  over Current. Use the GPUI paths override for all three builds.
  Keep executables in a separate bin directory for every batch here.
  Name all sample files as in the two-visible-window experiment. See
  [the raw dataset](raw/latency). Log the three new Rune events and two
  GPUI events with the same interaction trace target.

To build both physical inbox controls from the checkout with the changes,
run the following from its root on macOS. Set aside separate paths for
the application and test binaries on case-insensitive volumes.

```sh
set -eu
source_root=$PWD
tmp=$(mktemp -d)
mkdir "$tmp/src" "$tmp/tests"
git archive e71c10ef | tar -xf - -C "$tmp/src"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
(
  cd "$tmp/src"
  patch -p1 < "$source_root/scripts/explorer/controls/inbox-timing.patch"
  for build in Base Current; do
    if [ "$build" = Current ]; then
      for file in crates/moonframe/src/app/listeners.rs crates/moonframe/src/app/view.rs crates/moonframe-rune/src/lib.rs; do
        cp "$source_root/$file" "$file"
      done
    fi
    for host in gpui rune; do
      case "$host" in
        gpui) set -- -p moonframe --no-default-features --features markdown,alacritty,docs,messaging ;;
        rune) set -- -p moonframe-rune ;;
      esac
      cargo --config scripts/explorer/perf.toml test --locked "$@" --lib \
        --no-run --message-format=json > "$tmp/artifacts"
      exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$tmp/artifacts" | tail -1)
      cp "$exe" "$tmp/tests/$host$build"
    done
  done
)
sh scripts/explorer/controls/inbox-timing.sh "$tmp/tests" > "$tmp/inbox-hosts.csv"
python3 -B scripts/explorer/latency.py scripts/explorer/raw/latency > "$tmp/intervals.csv"
python3 -B -m unittest discover -s scripts/explorer
```

The join outputs microseconds. A negative `wake_to_poll` means a poll
had started before the wake marker. Inspect those overlaps individually.
The report excludes them from the wake-to-next-poll distribution. A
missing or ambiguous delivery, build entry or provider wake fails the join.

## Shared view conversion

Read [the experiment log](../../plans/view-cost.md) first. The build
script needs the commits 590f0222 and c0ad46e7 locally. Run from the repository root
at the revision that recorded these samples with an absolute target
directory. Keep the temporary archive through the last run. Both examples
load their app sources from it. The four probes add clocks only to the
archived sources. The two release controls use the ordinary history timers.

```sh
set -eu
out=$(mktemp -d)
CARGO_TARGET_DIR="$PWD/target" sh scripts/explorer/controls/build-view-cost.sh "$out"
for label in before after beforeProbe fieldsProbe treeProbe afterProbe; do
    "$out/inbox-$label" capture > "$out/$label.json"
    cmp "$out/src/scripts/explorer/raw/two-inbox.json" "$out/$label.json"
done
for test in explorer inbox probe; do
    python3 -B scripts/explorer/view_cost.py "$out" "$test" > "$out/$test.csv"
done
python3 -B -m unittest discover -s scripts/explorer
python3 -B scripts/explorer/report.py > "$out/report.md"
cmp "$out/report.md" plans/interaction-measurements.md
```

The three new CSVs stay in the temporary directory. The last commands
verify the checked-in [raw samples](raw/view-cost), including the probe
bounds and replay order. To summarize a fresh comparison, copy this
scripts/explorer directory to a temporary location, replace its three
raw/view-cost CSVs with the new ones and run that copy of report.py.
Use Python 3.10 or newer. Binary hashes identify the original measurements.
Build paths are embedded, so compiling in another directory can change them.

## Reader allocations and row reuse

Read [the results](../../plans/reader-cost.md) and run these commands at
the revision that recorded them, with c0ad46e7 available locally. Each
variant reads its own captured sources from its temporary archive. Keep
that archive in place until every replay is complete. A separate target
directory avoids replacing your ordinary examples with the controls.

```sh
set -eu
out=$(mktemp -d)
sh scripts/explorer/controls/build-reader.sh "$out" base baseCount reader readerCount reuse reuseCount
python3 -B scripts/explorer/reader.py "$out"
python3 -B scripts/explorer/reader.py > "$out/report.md"
cmp "$out/report.md" plans/reader-measurements.md
python3 -B -m unittest discover -s scripts/explorer
python3 -B -m unittest discover -s scripts/explorer/physical
```

The run writes explorer.csv, count.csv and time.csv in the temporary
directory. The no-argument form validates and summarizes the archived
[data](raw/reader). To summarize new observations, copy scripts/explorer
and replace the three CSVs under raw/reader in the copy. Keep the guest
results separate. The count builds add [counters](controls/allocations.rs)
via a [scratch patch](controls/allocations.patch). The time builds have
no allocator instrumentation. For reuse the script inserts one property
in both mounted copies of the measured inbox. Captures must match apart
from the explicitly pinned source changes.

For the VM comparison, use the Build and Two visible windows instructions
above with the reader baseline c0ad46e7 and again with just the two
reader files replaced. Keep the two binaries under bin/ and the two
independent apps in their own working directories, with RUST_LOG=warn.
Run GPUI then Rune before-a, Rune then GPUI after-a, GPUI then Rune
after-b and Rune then GPUI before-b. Keep the same two running processes
across the two consecutive after batches. Compile the
[display probe](../../plans/physical-display.md) and start it inside
the guest 0.3 seconds before each paired visible probe. The original
12-second recording was too short for some six-cycle batches. Allow
30 seconds and wait for both probes to exit. Compress the raw display
CSV with gzip -n. The matching pair text stays uncompressed.

```sh
raw=scripts/explorer/raw/reader/vm
python3 -B scripts/explorer/physical/analyze.py "$raw/rune-after-a.csv.gz" --pairs "$raw/rune-after-a.txt"
python3 -B scripts/explorer/physical/analyze.py "$raw/gpui-check1.csv.gz" --pairs "$raw/gpui-check1.txt"
```

The extra clock files are three openings per host over 12 seconds,
with two further GPUI checks over nine seconds each. These are separate
validation runs. A failed clock join invalidates target counts for the
whole batch. Keep every valid click-to-visible sample.

## Checked rows

Read [the experiment journal](../../plans/checked-rows.md). Run at the
revision that recorded the [samples](raw/checked) with 3264c67c available
locally. From the repository root on macOS with Python 3.10 or newer,
use an empty output directory. All six old reader controls also need
3264c67c for the original component digest.

```sh
set -eu
out=$(mktemp -d)
sh scripts/explorer/controls/build-checked.sh "$out" base baseCount after afterCount
python3 -B scripts/explorer/checked.py "$out"
python3 -B scripts/explorer/checked.py > "$out/tables.md"
cmp "$out/tables.md" plans/checked-measurements.md
python3 -B -m unittest discover -s scripts/explorer
```

The build script copies each release from an isolated source archive
and runs the ignored heap measurement in both uninstrumented builds.
Keep the archives in place through the whole run. The paired replay uses
the same opt-in in both owners. The new churn example compares both
modes. The two Count variants instrument only the scratch builds.
Hashes identify the original binaries. Local paths can change hashes.

The directory argument collects fresh CSVs into the output directory.
With no arguments the analyzer checks the committed samples and prints
their tables. To report a fresh run separately, copy scripts/explorer
and replace the six CSVs under raw/checked in the copy. The early
directory contains the separate experiment before adding the sustained
miss policy. Exclude it from the final comparison.

For the six churn scenarios the build order is base, after, after,
base. Each batch runs all scenarios in both modes, alternating which
mode starts. Each scenario records the first installation separately,
one warmup update and 30 measured updates. The full and isolated replay
modes rotate the executable order at every sample. The allocation
experiment uses the first four samples per batch, including warmup.
Heap runs retain all 35 observations per combination, including both
empty endpoints.

## Row transfer and a third workload

See [the transfer journal](../../plans/row-transfer.md) and the
[separate renderer experiments](../../plans/frame-work.md). Use a
checkout of the revision that added this comparison, with 1b1253bf
available locally. Run from the repository root on macOS. The older
checked-row comparison above now also needs 1b1253bf for its after build.

```sh
set -eu
out=$(mktemp -d)
sh scripts/explorer/controls/build-checked.sh "$out" --transfer base baseCount
sh scripts/explorer/controls/build-checked.sh "$out" --transfer after afterCount
sh scripts/explorer/controls/build-checked.sh "$out" --transfer baseThird afterThird
python3 -B scripts/explorer/transfer.py "$out"
python3 -B scripts/explorer/transfer.py --report "$out" > "$out/new.md"
python3 -B scripts/explorer/transfer.py > "$out/archived.md"
cmp "$out/archived.md" plans/transfer-measurements.md
python3 -B -m unittest discover -s scripts/explorer
```

The first two invocations create four independent archives. Keep them
in place for the third, which installs the Commonplace example into
both uninstrumented builds. Both owners enable reuse in the paired
replay. Both counted controls use the same patch. The six churn scenarios
and three Library scenarios each use the batch order described above.
The [raw folder](raw/transfer) includes all seven CSVs and binary hashes.
To inspect one Library run separately, use `"$out/third-after" --reuse`
or omit the flag to run the unmodified callback.

## Native work by pane

The [joint report](../../plans/native-panes.md) links both measurement
journals and includes the first-frame growth check. The GPUI and Rune
probes use isolated source archives, one host at a time. To validate the
archived evidence without building a renderer, run from the repository root

```sh
set -eu
python3 -B scripts/explorer/gpui-panes/measure.py scripts/explorer/gpui-panes/raw.csv
python3 -B scripts/explorer/rune-idle/report.py scripts/explorer/rune-idle
python3 -B scripts/explorer/panes.py | cmp - plans/pane-measurements.md
python3 -B -m unittest discover -s scripts/explorer
```

For [the independent fresh-build controls](../../plans/incremental-validity.md)
run `cargo test --locked -p moonframe-docs --example inbox --example third incremental_`.

## Current viewport controls

Read the [joint report](../../plans/current-bounds.md), [GPUI timings](../../plans/gpui-bounds.md),
[Rune timings](../../plans/rune-bounds.md) and [core checks](../../plans/viewport-validity.md).
The following commands run from the repository root. Keep other builds
stopped during timing. The first block checks the fixed-window GPUI case
and reports the archived measurements.

```sh
set -eu
d=$(mktemp -d)
sh scripts/explorer/clip/run.sh "$d"
cmp "$d/controls.csv" scripts/explorer/clip/controls.csv
python3 -B scripts/explorer/gpui-bounds/measure.py scripts/explorer/gpui-bounds
python3 -B scripts/explorer/rune-bounds/report.py scripts/explorer/rune-bounds
python3 -B -m unittest discover -s scripts/explorer
```

Use a fresh archive for stock Rune overscan. This control includes the
same observer and Moonframe indexed adapter as the narrower policy.
The timing binary had SHA-256
`d1b36efc7fd4767b7eca66e6542ef5121f90db4a783215238fcbf0505f2a6b36`.

```sh
set -eu
d=$(mktemp -d)
p=scripts/explorer/rune-bounds
sh "$p/build.sh" "$d" prepare
sh "$p/build.sh" "$d" stock
unset RUNE_VALIDATE
python3 -B scripts/explorer/rune-idle/measure.py "$d/stock" "$d/results"
python3 -B scripts/explorer/rune-idle/report.py "$d/results"
```

For the separate draw comparison, use an indexed binary built with
`paint.sh` as in the Rune journal. The diagnostic stock binary had SHA-256
`4c2e5cf358b242ca111850b3a90de309c54f2fee023e951311cf2d7a6b20defd`.

```sh
set -eu
p=$PWD/scripts/explorer/rune-bounds
d=$(mktemp -d)
sh "$p/paint.sh" "$d/pair"
sh "$p/build.sh" "$d" prepare
(cd "$d/src" && patch -p1 < "$p/paint.patch")
sh "$p/build.sh" "$d" stock
for binary in "$d/stock" "$d/pair/indexed"; do
    RUNE_VALIDATE=1 "$binary" tests::inbox:: --nocapture --test-threads=1 > "$d/${binary##*/}.txt" 2>&1
done
python3 -B "$p/validate.py" "$d" "$d/check" --logs --stock
python3 -B "$p/paint.py" "$d" --stock > "$d/check/changes.csv"
for f in bounds hit; do cmp "$d/check/$f.csv" "$p/$f.csv"; done
for f in changes scene; do cmp "$d/check/$f.csv" "$p/stock/$f.csv"; done
```

## Motion and continuous scroll

The [joint report](../../plans/motion-and-scroll.md) links the
[core identity tests](../../plans/transition-identity.md), [GPUI draw
budget](../../plans/gpui-safe.md) and [Rune continuous scrolling](../../plans/rune-scroll.md).
Each journal includes its reproduction commands. For the separate six-way
two-inbox motion replay run these from the repository root. It overlays the
current core transition module on the archived bounds fixture. Build stock
first. The narrow build changes the scratch copy of Rune in place.

```sh
set -eu
d=$(mktemp -d)
p=scripts/explorer/identity
for step in prepare stock narrow; do sh "$p/build.sh" "$d" "$step"; done
sh "$p/run.sh" "$d" "$d/logs"
python3 -B "$p/compare.py" "$d/logs" "$d/results"
cmp "$p/frames.csv" "$d/results/frames.csv"
python3 -B -m unittest discover -s scripts/explorer
```

## Live development

Run `just live-edit` to exercise action discovery, explanation, preview,
reload and undo without accessing personal files. See the [experiment
record](../../plans/live-development.md) for native tests and limitations.

Use `just actions --inspect --operate` to [query, watch and explain](../../plans/live-actions.md)
the current synthetic session. `just authoring` runs the [paired Luau
comparison](../../plans/framework-progress.md#measuring-the-luau-helper).

The [component capture experiment](../../plans/live-capture.md) includes
a one-shot app check and raw samples for both hosts and the release control.

Run `just window-agent gpui` or `just window-agent rune` to inspect the
synthetic inbox through [one read-only private connection](../../plans/window-agent.md).
The [release samples](raw/live/window-session.csv) isolate the UI cost of
picking, checking and releasing the saved draw.

Set `MOONFRAME_INBOX_EDIT=reversible` for the [authorized live edit](../../plans/window-edits.md).
[Raw timings](raw/live/window-edits.csv) cover a private preview, apply
and undo. The process test accepts `--mode read`, `--mode preview` and
`--mode reversible`.

Set `MOONFRAME_INBOX_EDIT=presentation` to try spacing and text styles.
The process test's `--mode presentation` selects a new conversation after
applying the change and recovers the original style while keeping that
selection. See the [large list workload](../../plans/window-large.md) and
[paired data source comparison](../../plans/window-indexed.md) for timings.

Compare the same Inbox in a headless workspace and a Rune process with
[window actions](../../plans/window-actions.md) enabled. The client reads
the protocol description, discovers the picked owner in Rune and lists
owners in the headless workspace. It selects the next unambiguous action
after the current selection from the catalog. The test checks
the public catalog, selected item, declaration and unknowns, rejects an
old revision and checks the selection again after recovery.

```sh
cargo build --locked -p moonframe-docs --example actions
cargo build --locked -p moonframe-app --no-default-features --features rune --example window_agent
uv --no-config run --no-project python -B scripts/explorer/window_session.py target/debug/examples/window_agent --mode presentation --compare target/debug/examples/actions
```

The [worker study](../../plans/window-worker.md) includes the release
command and [raw paired samples](raw/live/window-worker-ticket.csv).

For the same workflow on a real editor, see [DevTools Save](../../plans/save-action.md).
The [GPUI](../../plans/save-gpui.md), [Rune](../../plans/save-rune.md) and
[private stream](../../plans/save-session.md) tests use disposable projects.
The [release samples](raw/live/devtools-save.csv) separate typing, inspection,
capture, worker replay, host staging and recovery at 1 KiB and 64 KiB.

The [source worker study](../../plans/source-files.md) links the paired
headless editor probes and raw timings for each renderer. The
[guest screen analysis](../../plans/inspection-latency.md) uses archived
Explorer openings. To reproduce its checks run
`uv --no-config run --no-project python -B -m unittest discover -s scripts/explorer -p test_inspection_latency.py`.

The [two-process review](../../plans/review-session.md) exercises a new
client choosing a proposed edit and a developer reviewing the exact diff.
The [GPUI](../../plans/reload-gpui.md) and [Rune](../../plans/reload-rune.md)
watcher studies trace a separate native Save to the next headless frame.
The [presentation study](../../plans/presentation-study.md) uses an
isolated guest to observe the screen independently.

For the follow-up measurements see [shell reload](../../plans/incremental-reload.md)
and [first pixel](../../plans/first-pixel.md). To reproduce the
[reviewed write cases](../../plans/review-session.md#follow-the-receipt-to-the-tree)
on macOS or Linux, build the example and run the driver in this checkout.

```sh
cargo build --locked -p moonframe-docs --example review_hint
uv --no-config run --no-project python -B scripts/explorer/review_trial.py target/debug/examples/review_hint --repeats 5
```
