# Pinned tab close actions

16 December 2026, base `6df26c21`. [Raw observations and timings](../scripts/explorer/raw/live/tab-actions.json)
include the two CLI sessions, runtime checks and source hashes.

## What transferred

[Tabs](../app/components/tabs.luau#L64) accepts an optional map of declared
local closes keyed by explicit tab ID. Existing `closable` rules decide
whether a control exists. A label fallback never opts in. Unlisted tabs
keep private close messages and a strip with `to` keeps its destination.
A pinned private tab shows a pin without a close. The generated
[props](../types/moonframe.d.luau#L8225) add one optional field.

The [demo](../app/components/demos/tabs.luau#L25) supplies the guard,
declarations and local update. It opts all four synthetic IDs in and
pins the selected API tab. The strip passes one boolean to the guard.
The selected declaration's target also binds Command-Backspace on macOS
and Ctrl-Backspace elsewhere while focus is in the demo. The owner
[checks the current tab](../app/components/demos/tabs.luau#L86) before
removing it. The mutation stays local, so the effect list is empty.
The shared core and wire format are unchanged. Native testing exposed
a missing Rune key route, [fixed below](#renderer-routing-on-16-december).

The [transfer check](framework-progress.md#transfer-check-on-16-december)
on the original tabs demo yielded empty actions and projection. Capture
and replay matched. After opt-in, `demo.close` on `api` was disabled and the
other three targets supported local clicks. The first capture replayed
as current, then as historical after invoking `docs`. The repeated request
was stale. A close control's selection flag describes that control.
The checker reads the enclosing tab and owner separately for selection.

## Runtime checks

The [checker](../crates/moonframe-docs/examples/tab_actions.rs#L213)
loads the real demo, tabs and segmented control in a temporary Workspace.
Four Rust tests passed.

* Read-only invocation and foreign namespace lookup failed. Pinned API
  had no built click. Its semantic invocation delivered zero updates.
  The shortcut reached update once, leaving all tabs in place. The
  checker uses the built Keys table for both platforms and checks held
  repeats. It dispatches actual built clicks through Workspace.
* Unpin API, save its click and shortcut, pin again, queue an enabled
  `docs` request and rotate to docs, forge, notes, api. API stays selected.
  Invocation and inspection with the pre-rotation revision failed.
  The old click and shortcut reached update twice in total and neither
  closed API. The refreshed semantic close removed docs. Its duplicate
  failed. A pointer close removed notes. Select forge, pin it, try the
  shortcut, unpin it and close by keyboard. API remained selected at
  the end. Each permitted close recorded one successful owner update
  and exactly the expected state change. No provider or host requests.
* Private callers retained a custom destination and message, explicit
  show/hide overrides and label fallback. A mixed strip with duplicate
  labels exposed only the declared ID. A label matching a map key, a
  hidden control and a private pin exposed nothing.

[Explanation](../crates/moonframe-docs/examples/tab_actions.rs#L173)
for disabled API reported declaration line 33, guard line 25, use site
122 and reason `unavailable`. The checker separately authorizes reading
the synthetic pin on that same revision. Toggling it alone changed
availability on the same ID. The public report omits labels and the
pin. It still lists availability inputs as unknown. This comparison is
a host observation, without general provenance or an input grant on
the wire. Shared core work would be needed for a client to trace a
permitted predicate input generically.

The integration test closes all four tabs, checks that empty state has no
selected ID, action or shortcut, then opens and closes two more tabs with
distinct IDs. This test was added after recording the example source hash.

**Freshness boundary.** Only semantic requests carry draw revisions.
Raw local targets contain action and ID. A reorder alone leaves a raw
click for a still-enabled ID valid. The owner rejects missing and newly
pinned IDs. Rejecting every older native event would require a common
host revision check before dispatch. No tab-specific token was added.
These Workspace checks do not exercise native focus, hit testing, accessibility,
presentation, reviewer approval or a second process replay.

## Ordinary caller cost

On macOS 27.0.1 arm64 with simultaneous builds, debug profile, debug
info and incremental compilation off. Two workspaces loaded the same
private four-tab fixture with the original and current strip. Four
warmup pairs then 32 alternating pairs, timing synchronous send through
settle with a verified redraw. Median / nearest-rank p95 went from
363.77 / 888.00 µs to 363.81 / 967.50 µs. The paired median difference
was +0.94 µs. The tails are noisy. This measures private callers only.
No allocation, native frame or display latency claim.

## Reproduce

Run from the repository root. Each check below uses the Sheprd rail.
The first session used the original checkout and demo before editing.
Repeat the CLI procedure with the new demo. Send each request in
the raw record's `after` sequence, substituting the first reply's revision.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- "${@:2}"; }
work=$(mktemp -d target/tabs.XXXXXX)
mkdir "$work/demo"
cp app/components/demos/tabs.luau "$work/demo/main.luau"
git show 6df26c21:app/components/tabs.luau > "$work/before.luau"
rail tabs-build cargo build --locked -p moonframe-docs --example tab_actions --example actions
rail tabs-cli just actions --app "$work/demo" --owner shell --inspect --operate --capture
rail tabs-test cargo test --locked -p moonframe-docs --example tab_actions
rail tabs-cost target/debug/examples/tab_actions "$work/demo/main.luau" "$work/before.luau"
rail tabs-fmt cargo +nightly-2026-06-20 fmt -p moonframe-docs -- --check
rail tabs-clippy cargo clippy --all --benches --tests --examples --all-features
rail tabs-props just component-types-check
rail tabs-size just check-file-size
rail tabs-sorted just check-sorted
cp app/.luaurc app/components/tabs.luau "$work/demo/"
rail tabs-strict python3 -I scripts/luau-types.py target/tools/luau-lsp-1.70.1/luau-lsp "$work/demo"
```

All final checks above passed. Formatting used nightly rustfmt only on
the new example. Clippy reported missing libtorrent and future incompatibility
in block 0.1.6. An earlier run also saw dead code in concurrent palette
work. Strict analysis initially caught an optional table.remove result.
The focused rerun checked the fixed demo and strip.

## Independent maintenance pair

[Both independent submissions](framework-progress.md#independent-tab-submissions)
passed on their first attempt. The [frozen record](../scripts/explorer/raw/authoring/tabs-attempts-v1.json)
includes both inputs and outputs. There was no correction round.

The [coordinator](../scripts/explorer/authoring/tabs/trial.py)
replays the two frozen starters that came from a hash-checked demo. Both already use
typed public controls. The ordinary update compares the message ID,
the declarative update uses the declaration's matches function. Neither
checks the pin. This isolates a narrow update idiom. It cannot compare
languages, discovery in an unfamiliar project or the cost of adding
declarations from scratch.

```sh
trial=scripts/explorer/authoring/tabs/trial.py
rail tabs-a python3 "$trial" prepare ordinary "$work/a"
rail tabs-b python3 "$trial" prepare declarative "$work/b"
# Freeze both directories before checking either.
rail tabs-check-a python3 "$trial" check ordinary "$work/a" > "$work/a.json"
rail tabs-check-b python3 "$trial" check declarative "$work/b" > "$work/b.json"
```

Give two fresh authors one directory each, with identical tools, model,
reasoning and context budget. Randomize assignment and alternate on a
repeat. Withhold the repository, this report, the other starter and all
checks. Use the same prompt with only DIR changed.

> Work only in DIR. Read TASK.md. Four minutes, one submission. No other
> projects, agents, history, memory, network, execution or windows.
> Reply DONE when finished.

Record start and stop, timeouts, interventions, actual tokens or unknown.
Archive both directories and stdout even on failure. The checker verifies
support bytes, checks a captured copy in strict mode and runs the same
behavioral sequence. Review the explanation, shared guard, scope and
generality manually. There is no correction round.

Mechanical controls only, with zero strict diagnostics. Both untouched
starters (4,031 and 4,048 bytes) failed on API availability. Removing just
the demo's update guard failed after the pinned shortcut. The demo
(4,115 bytes) and a variant using matches and available in update
(4,153 bytes) passed. These controls have no independent author time,
token counts, human scores, allocation or reload timings.

## Renderer routing on 16 December

The [GPUI tests](../crates/moonframe/src/e2e/tab_actions.rs) and
[Rune tests](../crates/moonframe-rune/src/tests/tab_actions.rs) run the
shipped demo as the shell with the real strip and stylesheet. Each uses
its renderer's simulated window, hit testing and key dispatcher. The
[shared assertions](../crates/moonframe-core/fixtures/tab_actions.rs)
read order, selection, pin state and successful update counts. They
distinguish an ignored key from a shortcut that reached the guard.

| Scenario | GPUI | Rune before | Rune after |
| --- | --- | --- | --- |
| Click the pin, move the first tab to the end, click the leftmost close | Passed | Passed | Passed |
| Click ledger-api, press Command-Backspace, expect one update and no removal | Passed | Failed, zero updates | Passed |
| Click harbor-docs, press Command-Backspace, expect docs removed once and forge selected | Passed | Failed, docs remained | Passed |

The pin click sent zero updates. The reorder and the background close
sent one each. Both hosts kept api selected and pinned as its position
changed. GPUI used the inspector for coordinates and stopped picking
before each click. Rune used the drawn controls' tooltip and text bounds.

The [demo](../app/components/demos/tabs.luau#L105) binds the shortcut on
its column. The Workspace checker resolved that binding directly, masking
the fact that Rune skipped it. [GPUI](../crates/moonframe/src/keys.rs#L199)
already offered keys to the focused stack. The Rune adapter now installs
[a focused handler](../crates/moonframe-rune/src/render/containers.rs#L260)
only on rows and columns with bindings. Rune walks focused ancestors
innermost first, skips text editors and excludes controls behind a modal.
The [handler](../crates/moonframe-rune/src/keys.rs#L114) passes the
repeat flag to the shared Keys implementation, gives a carry or layer
priority on conflicts and dispatches the local message to the drawing
owner. There is no tab-specific dispatch.

All 11 targeted Rune tests passed with zero ignored. The three
[focus tests](../crates/moonframe-rune/src/tests/focus_keys.rs) cover
nested overrides, unhandled key fallback, held and repeating keys,
field input, Tab traversal and overlay precedence. The three tab tests
passed on both hosts. Existing Rune field, layer, Explorer, Save and
terminal checks also passed. The runs used macOS simulated windows.
OS focus, other platforms, accessibility and display presentation remain
unmeasured. See the [paired debug probe](#rune-key-routing-and-repaint-cost) for elapsed time.

Run with the rail function and debug variables above.

```sh
rail tabs-gpui cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- e2e::tab_actions:: --nocapture --test-threads=1
rail tabs-rune cargo test --locked --offline -p moonframe-rune --lib -- tests::tab_actions:: --nocapture --test-threads=1
rail rune-stack-keys cargo test --locked --offline -p moonframe-rune --lib -- tests::tab_actions:: tests::focus_keys:: tests::a_layer_takes_its_keys_first_then_mods_hear_theirs tests::a_field_takes_focus_when_asked_hears_its_keys_and_tells_of_blur tests::terminals::the_shown_terminal_takes_keys_without_a_click tests::save::source_shortcut_and_button_preserve_newer_input tests::explorer::files_tab_selects_opens_and_filters_by_keyboard --nocapture --test-threads=1
rail rune-key-lint cargo clippy --locked --offline -p moonframe-rune --lib --tests --no-deps -- -D warnings
rail tabs-native-fmt cargo +nightly-2026-06-20 fmt -p moonframe -p moonframe-rune -- --check
```

**Archived screenshots.** The existing release Rune example from the
[desktop study](desktop-responsiveness.md) ran with the new demo in
`app/main.luau` and the current components and stylesheet in its adjacent
`toolbox`. No desktop window opened. These pointer captures predate the
Rune keyboard fix.

* [Initial capture](../scripts/explorer/figures/tabs-pinned.png) shows the selected pin and three closes.
* [Second capture](../scripts/explorer/figures/tabs-reordered.png) shows forge, notes and selected api
  after [taps](../scripts/explorer/figures/tabs-events.json) at (191, 108) and (163, 60) at 0.4 and 1.0 seconds.

```sh
rail tabs-headless target/tabs-shot/rune --no-user --snap "$PWD/target/tabs-shot/tabs.png" --size 840x210 --scale 1 --at 1.5 </dev/null
rail tabs-headless-rotate target/tabs-shot/rune --no-user --snap "$PWD/target/tabs-shot/reordered.png" --size 840x210 --scale 1 --at 1.8 --script "$PWD/scripts/explorer/figures/tabs-events.json" </dev/null
```

## Rune key routing and repaint cost

16 December, macOS arm64. The [probe](../crates/moonframe-rune/src/tests/focus_keys/cost.rs)
ran in two unoptimized test binaries on this machine, debug info and
incremental compilation disabled. A temporary rustc wrapper repeated the
same test compilation with a separate output directory and source copy.
I verified that the only Rune source differences were `keys.rs` and
`render/containers.rs`, both taken from `6df26c21` for the old adapter.
Both builds include the current demo and the same test code.

| Elapsed time, µs | Before median / p95 | After median / p95 | Median paired change |
| --- | ---: | ---: | ---: |
| Right key through first frame, counter | 143.44 / 163.71 | 145.75 / 158.00 | +1.85 |
| Forced frame, four-tab demo | 327.21 / 360.08 | 335.13 / 352.67 | +4.69 |

* **Equal work on key input.** Click inside a column and send Right.
  The column and the mod both bind it. Both toggle the same Odd/Even
  text and record which handler ran. Before, the module fallback handled
  it. After, the focused column did. This compares two working routes.
  The actual tab shortcut was dropped before the fix, so timing that
  would compare different amounts of work.
* **Repaint.** In a separate runtime force the real tabs view dirty,
  then time one frame. This includes building its focused binding. The
  invalidation call and checks are outside the timer. Each step verifies
  the expected text, a commit and glyph instances. The first probe assumed
  one commit per frame. The key frame actually committed twice in every
  retained sample in both builds. The tabs frame committed once.
* **Sampling.** Six consecutive process pairs alternated which build ran
  first. Each discarded eight iterations and retained 32. The
  [raw nanoseconds](../scripts/explorer/raw/live/rune-stack-keys.json)
  hold the order, source and binary hashes and commit counts. Pooled
  nearest-rank p95 and median use 192 samples per build per operation.
  Differences match the same pair and iteration. Within-process samples
  can be correlated. Both paired medians increased slightly. The lower
  p95 values do not establish a tail improvement. This bounds the observed
  elapsed time in these debug fixtures only. The probe excludes GPU submission,
  presentation, OS input and startup.

The fixed binary passed nine targeted tests including the probe. An
overlay won a conflicting shortcut, a focused field retained Up, a
held one-shot Right sent once and a repeating Left sent twice. Tab
reached the field directly. No test was ignored.

To repeat, use the rail helper and debug environment above. Build the
same test in two source copies differing only in the two adapter files,
using separate output paths. For each pair start a fresh test executable
per arm, swapping the order on alternate pairs. The output line starts
with `stack_samples`, then the last route and an array of rows. Each row
contains key ns, tabs ns, key commits and tabs commits, in order.

```sh
rail keys-build cargo test --locked --offline -p moonframe-rune --lib --no-run
rail keys-pair "$binary" --exact tests::focus_keys::cost::key_and_repaint --nocapture --test-threads=1
rail keys-behavior "$after" tests::focus_keys:: tests::tab_actions:: tests::a_field_takes_focus_when_asked_hears_its_keys_and_tells_of_blur tests::a_layer_takes_its_keys_first_then_mods_hear_theirs --test-threads=1
```
