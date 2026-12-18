# GPUI custom and synthetic accessibility presses

[Independent GPUI 0.3.0 patch with 20 tests](../scripts/explorer/custom-press/gpui.patch) · [Results](../scripts/explorer/raw/custom-press/summary.json) · [SHA-256 manifest](../scripts/explorer/raw/custom-press/checksums.sha256)

The [listener guard](listener-press.md) protected ordinary buttons and links but broke two extension points. Its accessibility hook received no layout rectangle, and a synthetic leaf with visible bounds and a valid explicit listener could never receive Click. It also authorized some presses before the final node properties were known.

| Headless GPUI | Earlier cases | New cases | All passed |
| --- | ---: | ---: | ---: |
| [Stock](../scripts/explorer/raw/custom-press/stock.log) | 1/12 | 1/8 | 2/20 |
| [Button guard](../scripts/explorer/raw/custom-press/visible.log) | 5/12 | 1/8 | 6/20 |
| [Listener guard](../scripts/explorer/raw/custom-press/listener.log) | 12/12 | 0/8 | 12/20 |
| [Revised](../scripts/explorer/raw/custom-press/revised.log) | 12/12 | 8/8 | 20/20 |

One run per arm, with the same test source and GPUI test platform. The [new tests](../scripts/explorer/custom-press/custom.rs) use real elements, a synthetic subtree builder, AccessKit requests, registered Window listeners and pointer receipts. The three negative controls use the previous diagnostic selector. The revised library has a separate binary and no selector. These cases measure correctness only.

## Observations and decision

* At 2× scale a 200 × 32 point element supplies a 400 × 64 pixel rectangle to the hook. Its replacement x range of 32–96 pixels survives. At 1× a custom 80–140 range clips to 80–96 inside a 96-point viewport. The fallback reaches its owner once. Moving fully outside delivers nothing. A test-window click at (130, 16) still reaches the neighbor.
* The owner hook, the later `parent_node()` hook and a synthetic leaf each received the same seven requests. Only the partially visible and restored states delivered. Fully clipped, missing bounds, hidden, disabled and withdrawn Click states stayed silent. The previous listener guard delivered every late-parent request and no leaf request.
* A visible synthetic leaf may invoke its own explicit listener. With no listener it never synthesizes a pointer press. Removing the leaf also blocks a freshly registered handler on its old ID. Translating a 64-point leaf by 80 points at 2× left 32 physical pixels in its local rectangle. Skew was rejected.
* The [candidate](../scripts/explorer/custom-press/press.rs) keeps the original hook order and computes eligibility after both hooks, using the owning layout intersected with the content mask. Real nodes can fall back to the visible center. Synthetic nodes are listener-only. Transform and blocked state travel with prepaint. If an ancestor becomes hidden or disabled or its transform changes after descendants have registered, the candidate removes their entries. Each ID is appended once and drained at most once. This uses an extra vector of IDs and no second tree walk. On the next ordinary frame the descendants work again.

## Scope and limits

This policy requires a current, enabled, advertised Click with positive visible bounds. Custom targets extending outside the owner are limited to its clip. A late ancestor transform revokes descendant presses for that frame even if the transformed child might remain visible. Repeating such a mutation every frame can keep them unavailable. Set stable ancestor transforms in the first hook. The implementation handles axis-aligned transforms and declines non-axis or singular transforms. The transform experiment covers translation and skew. Arbitrary occlusion, reuse of the same ID for another command and OS VoiceOver behavior remain outside this study.

The [build](../scripts/explorer/raw/custom-press/build.log) reached the 270-second limit in Moonframe after emitting GPUI and its dependencies. The captured rustc invocation let us rebuild just GPUI in scratch. The [first attempt](../scripts/explorer/raw/custom-press/compile.log) called a missing rectangle method. The [successful compile](../scripts/explorer/raw/custom-press/compile2.log) uses coordinate midpoints and retained a dependency warning about backtrace. The standalone runner forwards through two scratch-only adapters for private dispatch and tree capture. The [fresh application](../scripts/explorer/raw/custom-press/apply.log) used zero fuzz and matched all four implementation files byte for byte. The packaged tests use private access directly. The full upstream unit suite was not run. The initial format check used defaults for the temporary file. The [workspace-configured check](../scripts/explorer/raw/custom-press/rustfmt-workspace.log) passed with nightly-option warnings.

## Reproduction

From the workspace root, run the first check for offline replay. The remaining commands need locally cached macOS build inputs. Use a fresh scratch directory. The stock, visible and listener arms deliberately fail the new assertions. The diff applies to a pristine GPUI 0.3.0 package.

```bash
study=scripts/explorer/custom-press
work=$(mktemp -d)
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
custom_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
custom_check replay python3 -B "$study/replay.py" -v
custom_check capture bash "$study/build.sh" "$work"
custom_check stage python3 -B "$study/stage.py" "$work"
custom_check compile python3 -B "$study/compile.py" "$work"
custom_check control python3 -B "$study/link.py" "$work" control
custom_check stock env LISTENER_ARM=stock "$work/control" --test-threads=1
custom_check visible env LISTENER_ARM=previous "$work/control" --test-threads=1
custom_check listener env LISTENER_ARM=candidate "$work/control" --test-threads=1
custom_check link python3 -B "$study/link.py" "$work" revised
custom_check revised "$work/new-press" --test-threads=1
custom_check patch python3 -B "$study/stage.py" "$work" patch
custom_check apply python3 -B "$study/verify.py" "$work"
custom_check format rustfmt --edition 2024 --config-path rustfmt.toml --config skip_children=true --check "$work/upstream_tests.rs" "$study/press.rs"
```
