# Rune drag after a release

16 December 2026. The [Rune candidate](../scripts/explorer/input-drain/rune.patch)
can dispatch a lone press on a restart wait. What if a second gesture
arrives before the next admitted frame?

The [two focused Rune builds](../scripts/explorer/raw/drag-order/build.json)
agreed on every callback in [36 sequences](../scripts/explorer/raw/drag-order/samples.csv).
The candidate handled the first press before the drag in all nine
eligible cases. In all nine cases with a prior timer, it held the press
for the frame. Neither build skipped a move, issued a second release on
cancellation or committed during a wait.

| Termination | After 48 moves | Press on drag target |
| --- | --- | --- |
| Release inside | Up at 48 points | Once after Up |
| Release outside | Final move and Up at 100 points | None |
| Cancel, then release | Canceled Up at 48 points | None |

A button release queues a press that asks for a 30 s wake. On half the
trials a previous poll already scheduled a 60 s wake. The test presents
a restart wait, immediately presses another target, and presents a
further wait after each move and after termination. It admits a frame
every move, every six moves or only after release. Corresponding commit
counts from the first wait through release were 49, 9 and 1. Every
admitted frame accounted for exactly one poll including any early poll.
Once the runtime rested, advancing the wall clock origin consumed each
scheduled wake in order with one poll and zero additional commits.

These are deterministic runtime tests with real handlers and frame
processing. We supply the pacing decision and input directly. This tests
a sequence of adverse waits independently of how often a macOS window
would actually restart. It gives no timing or GPU evidence. See the
[controlled service trial](drain-control.md) for actual guest input.

## Reproduce

In the checkout, set `PIN` to the clean Rune checkout at
`a8ca769b944598e179f33cc6843629b90e6ca831` and `WORK` to an empty
scratch folder. The [previous staging helper](../scripts/explorer/input-drain/stage.py)
suppresses unrelated test registration in the private tree. The
[installer](../scripts/explorer/drag-order/install.py) selects the stock
wait target or patched runtime entry in the [same test](../scripts/explorer/drag-order/order.rs).
Both use Cargo's locked hot dependencies. The original run reused
an APFS clone of the earlier target cache. The focused builds report
unused helpers from the omitted tests. The recorded
[baseline](../scripts/explorer/raw/drag-order/base.log.gz) and
[candidate](../scripts/explorer/raw/drag-order/candidate.log.gz) keep the
compiler output with scratch paths replaced. The test itself checks the
queue at intermediate frames, callback order, capture, commits and polls.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$WORK/target"
python3 -IB scripts/explorer/input-drain/stage.py "$PIN" "$WORK/base"
python3 -IB scripts/explorer/input-drain/stage.py "$PIN" "$WORK/candidate" --candidate
for arm in candidate base; do
    python3 -IB scripts/explorer/drag-order/install.py "$WORK/$arm" "$arm"
    cargo test --offline --locked --manifest-path "$WORK/$arm/Cargo.toml" -j4 -p rune --lib --features hot -- runtime::drag_order:: --nocapture --test-threads=1
done
```

From the extracted archive or checkout, the offline test checks the
recorded scenario order, event sequences and counts and rejects
corrupted receipts.

```sh
python3 -IB scripts/explorer/drag-order/replay.py -v
python3 -IB scripts/explorer/drag-order/replay.py --csv | cmp - scripts/explorer/raw/drag-order/samples.csv
```
