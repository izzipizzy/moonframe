# Dense GPUI controls during held input

**Recommend the [gesture-bindings candidate](../scripts/explorer/gesture-bindings/gpui.patch) for upstream review.** It prevented both stale callbacks in every revised process. I found no consistent extra redraw cost with 512 controls. Switching which build ran first changed the sign of the ordinary and pointer redraw differences. The clearest timing change was a small reduction in pointer dispatch cost.

[Raw launches](../scripts/explorer/raw/binding-cost/main.jsonl) · [Samples including warmups](../scripts/explorer/raw/binding-cost/samples.csv) · [Pairs](../scripts/explorer/raw/binding-cost/pairs.csv) · [Summary](../scripts/explorer/raw/binding-cost/summary.csv) · [Order check](../scripts/explorer/raw/binding-cost/balanced.csv) · [Hashes](../scripts/explorer/raw/binding-cost/checksums.sha256)

## Measured cost

Times are microseconds. Each build column is the median of 24 launch medians. The paired column takes revised minus stock within each pair, then the median of those differences. These operations can give different signs. The middle half and the final two columns also describe paired differences. Positive values mean the revised build took longer.

| Work | Stock | Revised | Paired change | Middle half | Stock first | Revised first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary redraw | 522.23 | 523.33 | −5.02 | −10.19 to +10.42 | −7.46 | +2.09 |
| Pointer held, redraw | 517.90 | 525.25 | −4.69 | −7.33 to +15.68 | −6.41 | +12.66 |
| Space held, redraw | 520.00 | 520.91 | −2.80 | −8.15 to +12.26 | −3.32 | −2.80 |
| Pointer down and up | 24.18 | 22.65 | −1.44 | −1.58 to −1.21 | −1.49 | −1.43 |
| Space down and up | 0.58 | 0.58 | 0.00 | −0.04 to +0.04 | +0.02 | −0.03 |

Every neighboring pair of comparisons used the same mode order and opposite build order. Averaging the two differences within each of these 12 blocks gave median redraw changes of −0.46 µs ordinary, −0.89 µs with pointer held and +0.38 µs with Space held. Six, five and six blocks respectively were slower. This sensitivity check gives little reason to expect a redraw win or penalty. The three median changes are each below 0.02% of an 8.33 ms frame budget in magnitude.

Pointer dispatch took less time in 24 of 24 pairs. The median saving of 1.44 µs for both edges amounts to about 0.017% of one 120 Hz frame. The complete two-draw pointer cycle had more dispersion, with a paired change of −11.02 µs and an interquartile range of −21.66 to +29.68 µs. The median differences in per-launch 95th percentile redraws were +6.48, −4.92 and +0.27 µs for ordinary, pointer and Space. Individual tail differences varied widely, including +128 µs in one pointer pair. These data do not establish a guaranteed bound on regressions.

## Work and correctness

The [real GPUI test window](../scripts/explorer/binding-cost/dense.rs) holds 32 rows of 16 colored 56 × 22 point Divs. All fit inside a 1024 × 768 point viewport. Each cell has a stable ID and rebuilt primary listener. Every fourth column also registers auxiliary click and drag, including the focus target at zero-based index 264. All 512 colors change on every measured redraw. A rolling checksum over the values, a construction counter, and the child bounds reported by GPUI prepaint check the work independently of elapsed time.

Each sample forces two complete redraws. The ordinary case sends no events. Other cases send a left mouse down at the target center or an unmodified Space down before both draws and the corresponding release afterward. Window.dispatch_event runs GPUI hit testing or focus routing and actual listeners. Every measured held sequence delivered once on up to the newest callback at the intended ID. Every ordinary case delivered zero callbacks. The harness verifies focus and absence of an unexpected drag. It checks the two draws, 1,024 cells constructed and 1,024 children prepainted in every sample. Across both builds this yielded 8,640 measured draws and 4,423,680 measured cell constructions, plus warmups.

Before and after each main trial window's measured section, 16 consecutive drains of the already parked executor yielded zero additional renders. That is 1,536 idle checks across the 48 processes. This tests deterministic quiescence without estimating idle power or OS wakeups. After timing, a separate control removes primary click on the first redraw but keeps auxiliary and drag, then restores click on the second. Both releases fired on stock and neither fired on revised in all 24 comparisons. Both subsequent fresh presses succeeded on every build. This deliberately different work stays outside timing.

In the [initial interleaved fixture](../scripts/explorer/raw/binding-cost/interleaved.rs) the [stock](../scripts/explorer/raw/binding-cost/smoke-stock.log) and [revised](../scripts/explorer/raw/binding-cost/smoke-revised.log) untimed checks each caught three draws rather than two. In pinned GPUI 0.3.0, window.rs dispatch_event refreshes on input modality changes and dispatch_key_event draws a dirty window before routing the key. The final harness primes each mode separately before its block. PRIME records one draw for ordinary and pointer and two for Space in both builds. The measured section does not price modality transitions. The [untimed sweep](../scripts/explorer/raw/binding-cost/check.jsonl) verified every mode permutation before timing began.

## Sampling and limits

The [runner](../scripts/explorer/binding-cost/run.py) used serial fresh processes on one Mac16,5 arm64 host running macOS 27.0.1. Each pair shared the mode order. A means stock and B means revised. Four consecutive pairs follow AB, BA, BA, AB. Each of the six mode permutations appears twice under each build order. A [two-pair pilot](../scripts/explorer/raw/binding-cost/pilot.jsonl) preceded the 24 main pairs. All pilot observations and the first six samples in each main mode are retained separately or flagged as warmups. No main process was discarded. The 5,184 main rows contain 864 warmups and 4,320 measured samples. The fresh process pair is the comparison unit. Adjacent pairs can share machine conditions.

For each mode and launch the [report](../scripts/explorer/binding-cost/report.py) pools 60 individual draw intervals for the median and nearest-rank 95th percentile. Dispatch uses the median of 30 down-plus-up sums. Cycle uses the median of 30 sums of both draws and any edges. Intervals use Instant around view update, refresh, draw and arena clear, or around dispatch alone. The cycle is the sum of these intervals. The trial loop stays inside one GPUI application update with explicit draws, so it excludes scheduling work between native events. It excludes event creation, assertions, output and gaps between timed calls. Quartiles use linear interpolation. Summary lo_us and hi_us are the 7th and 18th ordered paired differences. Under independent, continuous sampling they form a 97.73% distribution-free median interval. Here they serve as a descriptive check within one session. They span zero for each redraw mode.

Both private builds used rustc 1.100.1 at optimization level 3 with debug assertions off for GPUI and the harness. The [cached dependency graph](../scripts/explorer/raw/binding-cost/inputs.log) was built under the previous debug profile with GPUI test support. The first [hash inventory](../scripts/explorer/raw/binding-cost/proof.log) only recognized the macro library because Cargo passed metadata files. The final inventory covers the corresponding rlibs too. Both libraries emitted the same unused backtrace dependency warning. Stable rustfmt warned about nightly-only settings.

These are headless CPU measurements of one intentionally dense, fully rebuilt layout. No text shaping, virtualization, Luau execution, GPU presentation, OS input latency or sustained hardware idle measurement is included. Use the [live Luau study](binding-window.md) for guest callback behavior. Before adopting a new pin, run production-profile workloads and upstream interaction tests, particularly hover and tooltip behavior, touch, chords and active drag sessions. No VM, shipping code or dependency changes were used here.

## Reproduce

Python standard library replay uses only this study and its matching raw folder in their original relative positions. The independent checks reconstruct all four CSV files, verify every data checksum and work count, and check order, outcomes and source identities. All eight tests passed both in place and in an extracted ZIP. Damaging the temporary CSV failed reconstruction and manifest validation. Reducing one raw prepaint count also failed the work check.

```bash
p=scripts/explorer/binding-cost
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
binding_cost_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
binding_cost_check replay python3 -B "$p/replay.py" -v
binding_cost_check extract python3 -IB "$p/extract.py"
```

To build on macOS, use the same checkout and retained clean cache from [gesture-bindings](gesture-bindings.md). Set cache to its clean directory with args.json, artifacts.jsonl and all referenced Cargo artifacts available. The [builder](../scripts/explorer/binding-cost/build.py) copies the registry package twice, applies the candidate once at zero fuzz and reuses the recorded rustc dependency arguments with private outputs. The source check verifies the stock tree against the registry and limits revised changes to Div and the bundled test module. Use a fresh scratch directory and a quiet timing window.

```bash
work=$(mktemp -d)
for arm in stock revised; do
    binding_cost_check "$arm-lib" python3 -IB "$p/build.py" "$cache" "$work" "$arm" library || break
    binding_cost_check "$arm-harness" python3 -IB "$p/build.py" "$cache" "$work" "$arm" tests || break
done
binding_cost_check inputs python3 -IB "$p/proof.py" "$cache" "$work"
binding_cost_check check python3 -B "$p/run.py" "$work" check > "$work/check.jsonl"
for phase in pilot main; do
    binding_cost_check "$phase" python3 -B "$p/run.py" "$work" "$phase" > "$work/$phase.jsonl" || break
done
```

Rebuild all four CSV files from the fresh main.jsonl in scratch. Exclusive creation keeps existing tables intact.

```bash
binding_cost_check tables python3 -IB - "$p" "$work" <<'PY'
import sys
from pathlib import Path
sys.path.insert(0,sys.argv[1])
import report
report.RAW=Path(sys.argv[2])
for name, data in report.tables().items():
    with (report.RAW / name).open("xb") as out:
        out.write(data)
PY
```
