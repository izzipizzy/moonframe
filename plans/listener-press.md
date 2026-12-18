# GPUI explicit accessibility presses

[Upstream patch with tests](../scripts/explorer/listener-press/gpui.patch) · [test matrix](../scripts/explorer/raw/listener-press/summary.json) · [checksums](../scripts/explorer/raw/listener-press/checksums.sha256)

The [previous experiment](visible-press.md) exercised the pointer fallback in the guest. This experiment delivers AccessKit requests to GPUI 0.3.0’s real window handler, including controls with an explicit Click callback. No Moonframe pin, renderer, OS settings or vendored code changed.

| Same 12 headless cases | Passed | Failed |
| --- | ---: | ---: |
| [Stock](../scripts/explorer/raw/listener-press/stock-final.log) | 1 | 11 |
| [Previous button guard](../scripts/explorer/raw/listener-press/previous-final.log) | 5 | 7 |
| [Revised candidate](../scripts/explorer/raw/listener-press/candidate-final.log) | 12 | 0 |

These are targeted regression cases, one run per arm. A failure means at least one assertion in that case failed. They give no estimate of prevalence or performance.

## What changed

The previous guard protected explicit Button listeners, including disabled Buttons. A Link with the same listener still fired when fully clipped or disabled. With pointer fallback, requests for a partial and then hidden Link hit the neighbor both times. A listener registered directly on a removed ID also fired despite absent geometry. The earlier check rejected empty rectangles but let missing entries through.

The candidate records logical click bounds only for a current element advertising Click that is enabled and has a nonempty intersection with its content mask. It clips reported bounds for such controls and Buttons, including disabled Buttons, and checks map membership before either dispatch path. GPUI clears the map at frame start. Non-Click actions bypass the guard. No timer, new cache or extra traversal is involved.

The [tests](../scripts/explorer/listener-press/listener_press.rs) move a 96-point control inside a 96-point clip. At offsets 0, 80, 104 and 0, the revised tree reports widths of 96, 16, 0 and 96 points after accounting for window scale. Button and Link each produce exactly one intended receipt, one intended receipt, none, then one again. Explicit actions do not also synthesize pointer presses. A real test-window mouse click at (152, 16) reaches the neighbor. A hidden Link’s Focus listener still runs. Removing Click from a retained node prevents both an unadvertised direct callback and a fallback onto its neighbor.

The disabled cases leave both handlers attached and set the AccessKit disabled flag through a forwarding GPUI element. The same ID delivers once, zero times, then once across enable, disable and re-enable. A removed ID cannot invoke an orphaned handler. All three arms already reject an old ID when a new ID takes the same place and label.

## Scope and compatibility

* This tests the last rendered frame, a content mask and layout movement. It does not establish behavior for overlapping surfaces, identity reuse under the same ID, changes before redraw, VoiceOver navigation or macOS AX delivery. The test sends Focus to an explicit listener and makes no claim about OS focus. There is no automatic reveal.
* The stricter contract rejects bare Window listeners without a matching enabled, laid-out node advertising Click. This also excludes synthetic children without entries in GPUI’s layout map. Upstream should decide whether those need an explicit source of validated bounds. The patch writes final bounds after the element’s accessibility hook. Custom hooks reading or replacing those bounds need compatibility review.
* One disposable build selected each source arm via an environment variable. Only the runner exposes two adapters, for the private dispatch function and captured tree. The standalone test body uses those adapters at two call sites. The patch contains private in-crate tests, with no adapters, arm switches or Moonframe dependencies. [Application with zero fuzz](../scripts/explorer/raw/listener-press/apply.log) matched both candidate implementation hashes and the full Rust test source. The packaged upstream crate’s full unit suite was not built. This avoids its missing font fixtures.
* [Staging pilot](../scripts/explorer/raw/listener-press/stage.log) used an anchor absent from the previous patch. [First compile](../scripts/explorer/raw/listener-press/link.log) caught a redundant IntoElement impl and ambiguous id method. The [first test pilot](../scripts/explorer/raw/listener-press/pilot.log) compared device pixels to points. The first ten-case runs are retained alongside the final twelve. Stable rustfmt reported unsupported nightly options. Logs normalize local paths.

## Reproduce

From the workspace root with the pinned packages cached locally, use a fresh scratch directory. The two controls are expected to return failed assertions. The [offline replay](../scripts/explorer/listener-press/replay.py) checks exact test names, failures, receipts, hashes and test source equivalence without compiling Rust.

```bash
study=scripts/explorer/listener-press
work=$(mktemp -d)
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
check replay python3 -B "$study/replay.py" -v
check stage python3 "$study/stage.py" "$work"
check build bash "$study/build.sh" "$work"
check link python3 "$study/link.py" "$work"
check candidate env LISTENER_ARM=candidate "$work/press" --nocapture --test-threads=1
check stock env LISTENER_ARM=stock "$work/press" --nocapture --test-threads=1
check previous env LISTENER_ARM=previous "$work/press" --nocapture --test-threads=1
check patch python3 "$study/stage.py" "$work" patch
check apply python3 "$study/verify_patch.py" "$work"
```
