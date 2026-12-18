# Native clipping and Japanese composition

16 December 2026. [Scratch probes](../scripts/explorer/native-boundaries/) · [Raw runs](../scripts/explorer/raw/native-boundaries/) · [Earlier macOS measurements](os-guard.md)

**Clip both the button and its exposed label in Rune. GPUI only needed the button change for this fixture.** In one paired headless trial per renderer, both states hit at 20.5 and 81 points before and after. The 83 and 121 point hits disappeared with the patches. Layout remained 160 × 28, visible width 82. These are consumer results on live renderer trees, with no new macOS or VoiceOver measurement.

| Renderer | Original width | Patched width | Independent controls |
| --- | ---: | ---: | --- |
| [GPUI](../scripts/explorer/raw/native-boundaries/gpui-pair.log) | 160 | 82 | Disabled clicks inside and outside and the enabled outside click kept the counter at 0. The enabled inside click delivered 1. |
| [Rune](../scripts/explorer/raw/native-boundaries/rune-pair.log) | 160 | 82 | Pointer containment stayed true inside and false outside. Disabled AX click declined, enabled click delivered 1. |

The [first Rune assertion](../scripts/explorer/raw/native-boundaries/rune-verified.log) expected the deepest ID to be the button. At 81 and 83 the actual hit was its Label child spanning x = 44 to 116. The [button-only patch](../scripts/explorer/raw/native-boundaries/rune-button-only.log) fixed 121 but still hit the label at 83. The final Rune test follows parent links from the deepest hit to the guarded ID. The revised patch clips labels too. GPUI tests the button ID directly.

## Where the rectangles diverge

The [shared fixture](../crates/moonframe-core/fixtures/guard-visibility.luau) puts the lower of two Synchronize buttons in a row 82 points wide. The button requests 160. The tests identify it by renderer ID in each disabled and enabled frame. Each test hands the renderer’s complete tree to the pinned AccessKit consumer, calls `root.node_at_point` with the same `common_filter` as the macOS adapter and checks the returned identity. Coordinates are relative to the root at 1×, halfway down the button. A miss means the result was not that button. No host input or new guest input was used.

* GPUI 0.3.0, `src/element.rs:449`, scales layout bounds directly. The [candidate](../scripts/explorer/native-boundaries/gpui.patch) intersects button bounds with the current content mask before scaling. It leaves the original layout, pointer hitbox and `window.a11y.node_bounds` action coordinates untouched.
* Rune a8ca769, `crates/rune/src/a11y/node.rs:87,204`, hashes and emits the drawn rectangle. The [candidate](../scripts/explorer/native-boundaries/rune.patch) intersects button and label rectangles with the existing parent screen clip divided by scale in both paths. Changing only the emitted node could leave a stale frame when just the clip changes. Scroll subtrees keep content coordinates because the scroll-only path updates only the viewport transform (`a11y/tree.rs:158`). The candidate also skips flying launches.
* The pinned macOS adapters 0.26.3 and 0.27.2 call the corresponding consumers 0.38.0 and 0.39.2. Their `src/node.rs` hit tests descend children first and test each included node’s own rectangle. They do not reject descendants at a parent clip boundary. A parent flag alone cannot fix this fixture.

These are narrow upstream candidates. Before broadening them, check moving clips through incremental tree updates, scrolling, transforms, fully clipped focusable buttons, named children and off-center activation. Repeat the earlier guest AX position and pointer probes on a patched build. The consumer result alone cannot establish the OS frame or VoiceOver behavior.

## Composition boundary

The [Luau input](../scripts/explorer/native-boundaries/composition.luau) records edit and submit messages. GPUI’s focused handler returned marked UTF-16 ranges 0..3 for かんじ and 0..2 for 感じ, then none at commit. Rune’s focused editor stored UTF-8 cursor pairs (9, 9) and (6, 6). A delivered Return during Rune preedit left the latter pair and produced no receipt. Rune then queued empty preedit, commit and a separate Return together before advancing a frame. Both hosts produced exactly one edit followed by one submit of 感じ. Rune emitted ICU4X warnings about missing Chinese/Japanese segmentation data. This probe makes no segmentation claim.

GPUI platform macOS 0.3.0 `src/window.rs:3020–3086` offers composing keys to `NSTextInputContext`. A handled event can return before application key dispatch. `doCommandBySelector:` has a separate path. The marked and insert callbacks at 3882–3922 call the same focused handler used by the test. GPUI Kit 8ee238f `crates/base/src/input/base/state.rs:5316,5601` reports UTF-16 ranges and withholds change events during marked edits.

Rune’s winit 0.30.13 `src/platform_impl/macos/view.rs:410–497` queues empty preedit then commit for a marked non-control insertion. The committed state suppresses forwarding that key as Enter. Rune `src/window/events.rs:396–429` routes IME and keyboard events separately. The editor consumes Enter while composing (`src/runtime/input/keys.rs:19`), and `src/edit/input.rs:327` clears preedit on commit. A later Enter is a distinct event.

These cases drive editor events directly. The [guest trial](os-guard.md) measured key posts and Luau receipts, with no record of which Return the candidate window consumed. To close that gap, trace monotonic per-event IDs, marked lengths and callback decisions around GPUI `handleEvent:` and winit `interpretKeyEvents` in a disposable guest with the synthetic input only. Correlate with the application’s next key dispatch. Do not synthesize an extra submit on commit.

## Reproduction

Start at the repository root on the same snapshot with cached dependencies and a fresh scratch path. The stage copies workspace crates and both pinned renderers, links read-only resources and exposes the already locked consumer versions to the two temporary tests. Cargo path overrides are local to each command. Rune warns that the path identity of its procwatch dependency differs. No repository manifests, dependency checkouts or production sources change. The paired switch is test instrumentation, excluded from the two upstream diffs. The second pass reuses one copied executable per engine.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
out=$(mktemp -d)
scratch="$out/study"
probe=scripts/explorer/native-boundaries
rail stage python3 -B "$probe/stage.py" "$scratch"
for engine in rune gpui; do
  rail ime python3 -B "$probe/ime.py" "$scratch" "$engine"
  rail patch python3 -B "$probe/patch.py" "$scratch" "$engine" --paired
  rail build bash "$probe/run.sh" "$scratch" "$engine" fast > "$out/$engine.log" 2>&1
  rail pair bash "$probe/pair.sh" "$scratch" "$engine" "$out/$engine.log" > "$out/$engine-pair.log" 2>&1
done
rail replay python3 -B "$probe/replay.py" "$out"
```

Setup pilots are retained. The first scratch name was already a task file, so staging and its build stopped. The first Rune copy caught a sibling’s mounted journey before the new module existed. The staged test excludes that unrelated module. GPUI’s first build lacked three bundled Markdown files, now linked into the stage. The first Rune editor build hit an unnecessary qualification lint. The retries select unoptimized renderer packages to limit build time. No timing comparisons come from these debug runs.

[Input hashes](../scripts/explorer/raw/native-boundaries/final-inputs.log) come from `hashes.py "$scratch"` after both patches. An [independent restaging](../scripts/explorer/raw/native-boundaries/recreate-final.log) matched them. Each paired log starts with the test binary SHA-256. The initial patch and failed runs remain available. Before hashing the published logs, absolute checkout and scratch prefixes were replaced with `<repo>` and `<scratch>`. Replay reads the sanitized logs. Rebuilding uses fresh build logs to locate the executables.

