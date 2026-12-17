# A press while Rune waits for a restarted display link

16 December 2026, macOS arm64. The [scratch patch](../scripts/explorer/input-drain/rune.patch)
against Rune `a8ca769b944598e179f33cc6843629b90e6ca831` dispatched one
eligible primary press before the next admitted frame. The view committed
once on that frame. This is an ordering result. **Visible latency and the
share of eligible Moonframe clicks remain unknown.** There was no VM run,
screen observation, forced start failure, pin change or production edit.

## What moved

[Input restart](input-restart.md) found a delay on short clicks when a
recent submission prevented an immediate frame. Here the macOS window
records whether pacing was stopped, calls the original `next_frame()`
once and returns the original target unchanged. Only a restarting
`Wait` considers input. Acquisition, frame advance and submission stay
below the early return. No new timer, redraw or extra frame is requested.

The candidate accepts one primary `Action::Press` on a wall-clock runtime
with an existing commit. It takes the queue temporarily to ask Rune's
existing `rests()` about other work, restoring the queue untouched on
refusal. Active hot sessions, motion, pending view work, outstanding
timer polls, even future deadlines, pending wakes, captured pointers,
mixed queues, playground and interaction or scene tracing stay on the
normal path. A press can qualify with an app poll installed.

The eligible path takes the pending transaction, runs the shared poll
with no input stamp, records that poll through Rune's existing resting
wake mechanism and runs the handler with its original arrival stamp.
The next admitted frame latches requests, schedules both sets of wakes
and commits dirty state. The early poll reads wall time. The real
`FrameClock::advance` test brackets the next logical time with wall reads,
checks an unchanged animation clock before admission and a single
`RESUME_STEP` after a 40 ms target gap.

## Evidence and limits

| Focused upstream run | Passed | Failed |
| --- | ---: | ---: |
| Unpatched, defaults plus hot | 65 | 0 |
| Clean patched, defaults plus hot | 74 | 0 |
| Clean patched, defaults | 73 | 0 |

All common tests match by name. Nine additions cover repeated wait
observations, unchanged Now/Tick decisions, idle, poll changes and wakes,
a subsequent routed key, drag move/up before press, key repeat,
composition and focus ordering, motion, timer fallback, frame clocks and
hot replacement. The hot test joins a private real Rune hub after proving
the runtime rests, advances its generation between wait and frame, and
requires only the replacement closure to run. No dynamic library was
loaded. IME events enter Rune's runtime directly. These tests use the real
runtime, its frame builder and pacing decisions as inputs, without an
OS event loop or GPU. Existing display-link tests exercise the opportunity
calculation separately.

The first runtime attempt failed two assertions. Without a preceding
pointer move the fixture queued two actions and was still animating.
The positive case now moves onto the control, steps until rest (bounded
at 120 steps), then sends down, one frame and up. The cold case remains
as a negative control. The guard was unchanged. See the retained
[attempts](../scripts/explorer/raw/input-drain/runs.json), including
the incomplete workspace, 270 s full build cutoff, cache miss, test
compilation error, diagnostic and clean retries. Exit codes are those of
the bounded wrappers. Focused builds exclude 1,631 unrelated test
registrations and retain unused-helper warnings.

Moonframe's enabled button uses `on_press_tx` in
`crates/moonframe-rune/src/render/leaves.rs` and its poll in
`crates/moonframe-rune/src/lib.rs` may schedule work such as map retries.
The callback shape fits. A live view can still have motion, hover work or
deadlines that disqualify it. A poll moved earlier can observe different
provider state. An intervening host wake can cancel the poll credit,
and attributing changes as dirty loses the original commit reason.
The suite does not prove equivalence for intervening updates, hide/show,
clipboard or popup effects. Keep this upstream experiment unshipped.
Before adoption count eligible and declined restarts in the actual app,
then compare tagged commits and changed pixels with the pinned control
for short and held clicks, continuous input and idle.

## Replay

From the extracted kit or checkout, run the two Python entry points.
They require only the standard library. Paths resolve from the script.

```sh
python3 -IB scripts/explorer/input-drain/report.py
python3 -IB scripts/explorer/input-drain/test_report.py
```

For a fresh macOS reproduction set `PIN` to the clean local Rune Git
checkout at the revision above and `WORK` to a new private scratch path.
Run each command separately, prefixed here with
`/Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name NAME -- timeout 270`
on the study machine. The recorded compiler was rustc 1.100.1.
The locked cache must include Rune's hot dependencies. The authorized
cache fill is listed in runs.json. Neither build edits the checkout.

```sh
D=scripts/explorer/input-drain
python3 -IB "$D/stage.py" "$PIN" "$WORK/focused"
python3 -IB "$D/stage.py" "$PIN" "$WORK/clean" --candidate
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$WORK/target"
cd "$WORK"
cargo test --locked --offline -j4 -p rune --lib --manifest-path focused/Cargo.toml --features hot -- --test-threads=1 runtime::timer_wake_tests:: runtime::on_key_tests:: runtime::tests::app_ime:: runtime::tests::window_wake:: platform::display_link::tests:: runtime::tests::pointer_drag::
cargo test --locked --offline -j4 -p rune --lib --manifest-path clean/Cargo.toml --features hot -- --test-threads=1 runtime::timer_wake_tests:: runtime::on_key_tests:: runtime::tests::app_ime:: runtime::tests::window_wake:: platform::display_link::tests:: runtime::tests::pointer_drag:: runtime::restart_tests:: hot::tests::restart_press_waits_for_handler_replacement
cargo test --locked --offline -j4 -p rune --lib --manifest-path clean/Cargo.toml -- --test-threads=1 runtime::timer_wake_tests:: runtime::on_key_tests:: runtime::tests::app_ime:: runtime::tests::window_wake:: platform::display_link::tests:: runtime::tests::pointer_drag:: runtime::restart_tests::
```

The patch also dry-applied to the full clean source before test selection.
The archive contains normalized gzip logs, SHA-256 checksums and build
metadata. `save.py` takes the study scratch directory with runs.json,
Cargo.lock and named transcripts plus an empty output directory.
