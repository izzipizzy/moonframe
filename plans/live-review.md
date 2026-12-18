# Live review in Tally

16 December 2026, shared checkout at `3315d225` plus the current changes.
The [frozen client](../scripts/explorer/authoring/intent/client.py) identified
opaque choice `c9` on a new action, accepted a denial without reporting
success, and verified the approved edit against the reloaded control.
A separate script requested undo on a fresh pick. Both test windows drew
the changed label and its restoration. User-visible presentation remains
unknown.

## What ran

* The [disposable copy](../crates/moonframe/src/e2e/palette_live.rs#L30)
  uses the bundled [Tally shell](../examples/pipeline/main.luau), style,
  sidebar, top bar, [Meetings page](../examples/pipeline/mods/meetings/main.luau#L716),
  feedback mod and ten shared components. The test excludes the board,
  agent and provider processes. An empty calendar with a fixed date supplies
  the Meetings input.
* The bundled Schedule button is inline. The fixture extracts that row
  into a mounted component, gives it a semantic identity and forwards its
  existing message to the parent. This adaptation is necessary because the
  grant only edits a picked component. The client has read and inspection
  access to that instance. Only the host reviews the Meetings consumer
  and its calendar input. No new authority or protocol method was added.
* The test drives the real sidebar selection and search update messages.
  The unsaved query is five bytes during refusal and apply, then eleven bytes
  before undo. The host checks the exact query in Luau state and the built
  search input before and after each review. Neither OS typing nor caret
  preservation is tested.
* The [GPUI](../crates/moonframe/src/e2e/command_palette/live.rs#L19)
  and [Rune](../crates/moonframe-rune/src/tests/command_palette/live.rs#L41)
  tests click the visible label in inspection mode. The host makes scripted
  decisions on three separate picks in one window. It first refuses a
  successful preview, then approves the change from `Schedule` to
  `Schedule later`, then reviews and approves the inverse against the newer
  query. This exercises wording only. No meeting is submitted.

## Timing and evidence

The [bridge](../scripts/explorer/live-review/run.py) runs the unchanged
Python submission for the two forward attempts. Since it asks once for
an outcome, the bridge inserts a separate public read before that request.
The [test host](../crates/moonframe/src/e2e/palette_live.rs#L267) gates
the worker until this probe returns `queued` and the old label is observed.
It services the client's actual read after review. This tests a scheduled
exchange. The frozen client cannot wait through a queued response by itself.

The host checks worker completion, commit and watcher progress between
test-window turns. Neither renderer update borrows a live workspace while
waiting. The test clock sleeps 2 ms between incomplete turns and uses
blocking pipe I/O outside the renderer updates. A production integration
would need completion wakes. After a successful write and watcher
reload, the host verifies the exact source across consumers, the new draw
and the unique expected text with positive clipped bounds. GPUI uses
inspector placements and Rune uses settled, non-exiting elements with
positive opacity. Neither observation proves unobscured pixels. The
client checks the same action at the loaded revision. Undo restores
the original bytes and carries no forward intent confirmation. The newer
search belongs to the parent mod. In every run the new pick still named
the applied component revision. The host recaptured the parent separately
before undo.

Three fresh processes per renderer used 1760 × 1080 test windows. All
six refused without a write, applied and undid successfully. Their 114 public
exchanges include 18 bridge probes. The label's clipped width changed from
68 to 118 and back in GPUI, and from 62 to 95 and back in Rune.
An exact position check failed in Rune. The changed text started at
x = 1632.015625 after apply and 1632 on the next pick in every run.
The verifier checks exact extents and rounded origins across these
observations. Subpixel position stability is unproven.

| Debug median in ms, range in parentheses | Refuse | Apply | Undo |
| --- | --- | --- | --- |
| GPUI | 30.5 (27.9–40.0) | 317.4 (271.3–325.9) | 261.4 (251.3–380.9) |
| Rune | 81.4 (70.6–82.0) | 129.0 (125.1–133.7) | 128.7 (112.0–142.1) |

`through_check_us` starts at host dequeue and ends at the label check,
before the final client read. It includes the probe, scheduling, scripted
decision and, for both writes, watcher delay and renderer checks. The
18 snapshots took 1.022–4.078 ms and worker replay took 16.850–46.059 ms.
The 12 approval checks took 0.195–1.623 ms. GPUI advances its test
clock during polling. Rune settles 30 simulated frames per observation.
Other builds ran concurrently. These numbers characterize this driver,
without measuring human review time, responsiveness or presentation.

## Reproduce

From an extracted benchmark archive, replay the transcripts against the
[exact input files](../scripts/explorer/raw/live-review/sources.json.gz).
Omit the snapshot option to check a working tree instead.

```sh
records=scripts/explorer/raw/live-review
python3 -B scripts/explorer/live-review/verify.py --snapshot "$records/sources.json.gz" "$records"/*.json
```

[Recordings](../scripts/explorer/raw/live-review/) include executable,
driver, client and fixture input SHA-256 hashes. The unchanged client hash is
`e0bac51e8b03ce9101fbf6d898854f73dd608c60e58c185c7ccf1fdb5101d31c`.
Use the numbered files for the table. The two `*-integrated.json` runs
repeated the full journey successfully after integrating background
catalogue preparation into the hosts. Keep them separate from the timing
series. Both earlier `*-probe.json` pilots
passed before recompiling with an additional input-node assertion. Their
source hashes identify files present at invocation, while their executable
hashes identify the earlier builds. [Development output](../scripts/explorer/raw/live-review/development.txt)
retains initial visibility checks and two compile failures fixed by keeping
the Rune element vector alive and using GPUI's public pixel conversion.
All five pre-existing journey controls passed. The new tests require the
bridge on stdin and are ignored in the ordinary Rust suite.

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"
}
rail live-rune-final cargo test --locked --offline -p moonframe-rune --lib --no-run
rail live-gpui-final cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio --no-run
# Use the executable paths printed by the two builds.
rune=target/debug/build/moonframe-rune/d94de27cd5ca9a8a/out/moonframe_rune-d94de27cd5ca9a8a
gpui=target/debug/build/moonframe/4115900a41ef93d6/out/moonframe-4115900a41ef93d6
out=$(mktemp -d)
for renderer in rune gpui; do
  binary=${!renderer}
  rail "live-$renderer-replicates" bash -ec '
    for i in 1 2 3; do
      python3 -B scripts/explorer/live-review/run.py "$1" "$2" "$3/$1-$i.json"
    done
  ' live "$renderer" "$binary" "$out"
  rail "live-$renderer-controls" "$binary" command_palette::journey:: --test-threads=1
done
rail live-check-records python3 -B scripts/explorer/live-review/verify.py "$out"/*.json
```

The [offline verifier](../scripts/explorer/live-review/verify.py) also accepts
`scripts/explorer/raw/live-review/*.json` against this checkout. It checks
input hashes, redaction, identity and revision continuity, clipped bounds
and dispositions. It cannot reconstruct the renderer from a receipt.
