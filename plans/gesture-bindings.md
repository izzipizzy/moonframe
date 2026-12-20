# What survives a GPUI redraw during a press?

A stable element ID let an old left-button down on a drag-only element call a newly attached click handler. The inverse also happened. A click-only down could start a drag and deliver a drop after the next frames added drag support. The [previous fix](button-interrupt.md) handled a frame with no bindings at all. Leaving even one unrelated binding attached kept the press alive.

[Standalone GPUI 0.3.0 patch](../scripts/explorer/gesture-bindings/gpui.patch) · [Regression cases](../scripts/explorer/gesture-bindings/bindings.rs) · [Callback observations](../scripts/explorer/raw/gesture-bindings/samples.csv) · [Checksums](../scripts/explorer/raw/gesture-bindings/checksums.sha256)

## Evidence

| GPUI 0.3.0 | Passed | Failed |
| --- | ---: | ---: |
| [Clean stock](../scripts/explorer/raw/gesture-bindings/clean-final.log) | 21 | 25 |
| [Previous candidate](../scripts/explorer/raw/gesture-bindings/prior-final.log) | 25 | 21 |
| [First draft](../scripts/explorer/raw/gesture-bindings/initial-final.log) | 44 | 2 |
| [Final candidate](../scripts/explorer/raw/gesture-bindings/revised-final.log) | 46 | 0 |

The earlier patch fixed four full withdrawals. The remaining 21 failures include eight gaps with another binding still attached, six newly introduced input paths, mismatched key and mouse releases, and five repeat cases. All four active drags on each build kept the original payload even when the source ended with no listeners. Same-kind replacements before activation delivered the latest callback. These are deliberate test cases, one run each, so the pass counts describe coverage rather than event frequencies.

Every case starts with a new headless GPUI test window. The same Div ID and focus handle survive two intervening draws with rebuilt closures. The CSV uses C for primary click, A for auxiliary click, D for drag and a dash for no binding. The three columns down, middle and up give the bindings at each draw. For a pending drag the threshold is crossed after the last draw. For an active drag the threshold is crossed before the first change. A distinct destination receives the actual typed payload. The test asserts active drag presence on both sides of the redraw and absence after release. Each case ends with a fresh pointer click that must call exactly one new handler. A BIND record prints only after those assertions and focus checks. Failing comparisons keep the actual callback names.

| Change during hold | Prior callback sequence | Required sequence |
| --- | --- | --- |
| Left down on D, change to C | click-new | none |
| Left down on C, change to D and cross threshold | drag-new, drop-new | none |
| Right down on CA, draw C then CA | aux-new | none |
| Down on CD, draw D then CD, release without motion | click-new | none |
| Right down then unmatched left up | aux-new, matching-up | matching-up, aux-new |
| C throughout with callback replacement | click-new | click-new |
| D throughout with replacement before threshold | drag-new, drop-new | drag-new, drop-new |
| Active drag, source loses listeners | drag-old, drop-old | drag-old, drop-old |

The matching-up marker is written between the unrelated release and the actual right release. It distinguishes an early auxiliary callback from delivery at the correct edge. The ordinary redraw controls rebuild the callback with the original label on the last frame. Replacement cases rebuild it with a new label. None compare closure addresses.

## Proposed rule

Record only the click and drag possibilities supported by the actual mouse button on down. Intersect each possibility independently with the bindings on every layout of that ID. A missing one stays canceled for this press even when restored. A matching release finishes that button's press even outside its hitbox. A surviving click still needs a hit, and a surviving drag still needs the threshold. Once GPUI has started dragging, leave its payload and destination handling alone.

For keyboard activation, store the unmodified Enter or Space key and focus generation only on a focused primary-click target. Clear that pending state on loss of the binding. A held repeat can preserve the same combination but cannot arm a new one. An unrelated or modified repeat cancels the old press. Require matching key and generation on release. The patch never moves focus.

Space down followed by blur and release, or blur and return to the same focus handle before release, produced no click on any build. Adding a held Space repeat after refocus delivered click-new on stock and the prior patch. The same two builds even accepted a held key with no initial down. A continuous matching repeat delivered exactly once on all builds.

The [first draft](../scripts/explorer/raw/gesture-bindings/first-gpui.patch) passed the first 38 cases. The expanded suite exposed a regression. Ignoring every repeat let Space up fire after a held Shift-Space event. Stock canceled that press. A held Enter between Space down and Space up also let the original press fire. The final revision cancels both and prevents the unrelated repeat from arming Enter.

The original [cached control](../scripts/explorer/raw/gesture-bindings/stock-final.log) had the same Div source as the registry but carried earlier accessibility instrumentation in three [other files](../scripts/explorer/raw/gesture-bindings/stage-clean.log). We rebuilt pristine GPUI separately. All 46 sequences matched. The CSV uses the clean rebuild under stock and records 138 rows across stock, prior and revised. The interim draft and cached control remain separate negative checks.

## Limits

These cases define a proposed continuity policy. A continuous same-kind binding on the same ID uses the latest callback, including a drag payload selected before threshold. If a different logical item should invalidate that gesture, use a different stable ID. This test cannot detect changes that disappear before layout. It checks callback and focus behavior, without measuring pressed styling, hover and tooltip changes, propagation stopped by descendants, simultaneous multi-button chords, touch, OS drag sessions or performance. Exercise those paths and run the full upstream GPUI suite before adoption. Rerun the [live Luau button study](button-interrupt.md) with this revision before making host claims. This round used real headless GPUI only. No guest, host interaction, production edits or dependency changes.

## Reproduce

From the worktree root, or an extracted kit with only the two gesture-bindings folders in the same relative locations, use Python's standard library.

```bash
p=scripts/explorer/gesture-bindings
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
gesture_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
gesture_check replay python3 -B "$p/replay.py" -v
gesture_check extract python3 -B "$p/extract.py"
```

The replay checks the fixture definitions, actual callbacks, Rust failure lists, patch contents, binary identities, source hashes and checksums. It rebuilds samples.csv byte for byte. The extraction check also damages only the temporary copy of the CSV and requires both reconstruction and manifest verification to fail.

For a new test run on macOS, use the full checkout with the pinned Cargo artifacts still present. Set cache to the retained clean build in [focus-policy](focus-policy.md) or an equivalent cache with its args.json, artifacts.jsonl and referenced dependencies available. The [stage log](../scripts/explorer/raw/gesture-bindings/stage-final.log) identifies those inputs. The compiler reuses the stored rustc flags and dependency paths, substituting private source and output directories. The optional stock command below links the original instrumented rlib. The clean control and all candidate arms start from pristine registry sources copied to scratch. The earlier and revised diffs are independent. [Restaging](../scripts/explorer/raw/gesture-bindings/restage.log) applied the saved patches with zero fuzz and matched all staged source trees. The final patch changes only src/elements/div.rs and adds src/elements/div/bindings.rs. The test file in the patch is byte-identical to the one linked as a separate rustc test executable.

```bash
work=$(mktemp -d)
gesture_check prior-stage python3 -IB "$p/../focus-policy/clean.py" "$cache" "$work/prior"
gesture_check clean-stage python3 -IB "$p/stock.py" "$work"
gesture_check initial-stage python3 -IB "$p/stage.py" "$work" --initial
gesture_check revised-stage python3 -IB "$p/stage.py" "$work"
for arm in clean prior initial revised; do
    gesture_check "$arm-compile" python3 -IB "$p/../custom-press/compile.py" "$work/$arm" || break
done
for arm in clean prior initial revised stock; do
    gesture_check "$arm-link" python3 -IB "$p/link.py" "$work" "$arm" || break
    status=0
    gesture_check "$arm-test" "$work/$arm-tests" --nocapture --test-threads=1 || status=$?
    printf '%s exit %s\n' "$arm" "$status"
done
```

Only revised should exit zero. The other arms should exit 101 with just the reported failures. The optional cached stock arm should match clean. The optional initial arm uses the saved first draft against the expanded suite. Its earlier 38-case runs are the unsuffixed stock, prior and revised logs with first-bindings.rs. Those logs use revised for that first draft. All eight replay tests passed after extraction, and the damaged CSV failed both checks. The saved compiler logs include the cached graph’s unused backtrace warning. Stable rustfmt reported unsupported nightly options.
