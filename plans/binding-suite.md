# GPUI 0.3.0 activation compatibility

**Use the [standalone correction](../scripts/explorer/binding-suite/gpui.patch)
for review.** Apply it to clean GPUI 0.3.0 in place of gesture-bindings.
The earlier candidate drops a click that upstream explicitly requires.
It returns an empty callback list where the test expects `["a"]`.
[Original failure](../scripts/explorer/raw/binding-suite/gesture/lib.log) ·
[Failure with overlap-press](../scripts/explorer/raw/binding-suite/both/lib.log) ·
[Corrected run](../scripts/explorer/raw/binding-suite/fixed/lib.log) ·
[Corrected with overlap-press](../scripts/explorer/raw/binding-suite/fixed_both/lib.log)

[Target totals](../scripts/explorer/raw/binding-suite/summary.csv) ·
[All test outcomes](../scripts/explorer/raw/binding-suite/cases.csv) ·
[Checksums](../scripts/explorer/raw/binding-suite/checksums.sha256)

Each arm retains the same 645 upstream entries. There are 542 library tests,
three integration tests, 17 tests in examples and 83 doctests. Ten upstream
entries are ignored in every arm. The last column includes added tests.

| Build | Upstream passed | Upstream failed | Added passed | Total listed |
| --- | ---: | ---: | ---: | ---: |
| Stock | 635 | 0 | 0 | 645 |
| Original gesture | 634 | 1 | 46 | 691 |
| Overlap alone | 635 | 0 | 26 | 671 |
| Original gesture + overlap | 634 | 1 | 72 | 717 |
| Corrected gesture | 635 | 0 | 50 | 695 |
| Corrected gesture + overlap | 635 | 0 | 76 | 721 |

## Why the two tests disagree

GPUI's [existing test](https://github.com/zed-industries/zed/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/src/elements/div.rs#L5791-L5803)
explicitly treats Enter and Space as one activation. It sends Space down,
then Enter up, with focus on the same element. It requires one click on A.
The [original patch](../scripts/explorer/gesture-bindings/gpui.patch#L155)
stores the down key with the focus generation and compares **both** on
release. That rejects the click even when the binding was never interrupted.
The original candidate's own `mismatched_key` case deliberately expects no
click after the same inputs across redraws. Passing that test concealed a
compatibility change.

The [correction](../scripts/explorer/binding-suite/gpui.patch#L155) consumes
the pending press on release. Either unmodified activation key can finish
it in the same focus generation. The released key still supplies the click's
button. The initiating key remains relevant to held repeats. A different or
modified repeat cancels the press, and a repeat cannot start a new one.
A drawn gap in the primary listener still revokes keyboard activation.
The correction leaves the candidate's pointer, drag and accessibility
behavior untouched.

In a separate callback run, only `mismatched_key` changed among the original
46 cases. The [old observation](../scripts/explorer/raw/binding-suite/gesture/bindings.log)
was `none`. The [new observation](../scripts/explorer/raw/binding-suite/fixed/bindings.log)
was `click-new`, reaching the current callback once across two redraws.
The corrected fixture explicitly changes that one expectation. The reverse
order also clicked. A listener gap, refocus, and modified release each
suppressed the click. Adding overlap-press changed no observed callback in
either matrix. These repeated checks are outside the totals.

Both combinations applied with zero fuzz in either order. All upstream
Div tests, including the hover, tooltip, touch and keyboard tests, passed
with the correction. The earlier [dense measurements](binding-cost.md)
and [guest checks](binding-window.md) used the earlier patch. Neither
measures this corrected build.

## Scope and method

The input is the published GPUI 0.3.0 crate at Zed revision
`531fd5df2f7fb9c6f8406f885c5254dfa5755ba9`. [Input hashes](../scripts/explorer/raw/binding-suite/inputs.json)
cover the package, the direct compiler inputs, cached argument and artifact
records, compiler version, patches, sources, fonts, binaries and study scripts.
The collector compares the registry tree to every archive file, excluding the
registry marker. Each tree digest hashes the sorted JSON map from relative
path to file SHA-256. BSD patch left a Div backup in each stacked tree.
The collector checks each against its first patch and records it separately.
The actual package files match byte for byte across patch orders. For each
gesture version, the gesture-first combination supplies the test results.

The [builder](../scripts/explorer/binding-suite/build.py) uses rustc directly
against the same cached debug graph in all arms, with the default features
plus test-support. It compiles the entire library test root with no
registration filter and builds an rlib for the other targets. This tests the
published sources with the host's cached dependencies. It does not resolve a
fresh dependency graph from the packaged lock or exercise other platforms,
optional features such as profiler, or the broader Zed workspace.

The corrected library builds cap code generation at two units to contain host load.
This comparison measures correctness only.

The [runner](../scripts/explorer/binding-suite/run.py) uses one test thread,
leaves upstream randomized iterations and seeds intact, and lists each
target independently. Both integration roots come from Cargo.toml. Of 47
example targets, six contain tests directly or through support modules.
The published manifest lacks the desktop launcher dependency gpui_platform.
A second copy of the examples excludes only the application import,
run_example and main from test builds. The tests are unchanged. Both image
examples exercise the shared fixture test, so each counts once under its own
target. These are headless tests. They say nothing about physical input,
desktop launches, presentation cost or VoiceOver. Rustdoc uses its normal
ignore policy. The eight ignored snippets are identified individually in
the [stock log](../scripts/explorer/raw/binding-suite/stock/doc.log).

[Initial attempts](../scripts/explorer/raw/binding-suite/pilots.log) are
excluded from the tables. The first executable name collided with the source
directory. Two subsequent links used metadata where rustc needed rlibs.
The fourth linked successfully and supplied the stock unit executable.
The first integration link needed the remaining library search paths from
the Cargo artifact stream. Under heavy host load the coordinator requested
a pause. I stopped four headless runs (exit 143) and retained the partial
output. Those attempts enabled the two opt-in timing probes. The complete runs start
from the beginning under the upstream default ignore policy, keeping both
manual timing probes in the inventory. After the guest session released the
host, at most two single-threaded library runs proceeded alongside one
serial build stream. The five build pilots exited 1, 1, 1, 0 and 1.
The rlib builds warned about an unused backtrace dependency. The headless
example builds also warn about unused launcher imports and code.

## Reproduce

Run the offline checks from the checkout or an extracted study with its
matching raw directory. Python uses only the standard library. The replay
compares target lists against individual outcomes, checks summary counts
and process status, and compares every upstream outcome to stock. It
requires the stated failure in both original gesture builds. It verifies
the combined test sets against the individual patches, checks the callback
differences and rebuilds both tables byte for byte. The extraction check also damages one table and
one test record in a temporary copy and requires both to be rejected.

```bash
p=scripts/explorer/binding-suite
check_suite() {
    local label=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$label" -- timeout 270 "$@"
}
check_suite replay python3 -IB "$p/replay.py"
check_suite extract python3 -IB "$p/extract.py"
```

To rebuild on macOS arm64 use Python 3.11 or newer, the installed crate and
its archive, the matching toolchain and the clean test-support cache from
[gesture-bindings](gesture-bindings.md). Set `cache` to the folder containing
args.json and artifacts.jsonl with their referenced outputs still in place.
The two missing compile-time fonts come from the package's own VCS revision.
The builds and tests below run serially. Use a new scratch directory and
keep any failed runs separate before repeating them.

```bash
set -e -o pipefail
work=$(mktemp -d)
rev=531fd5df2f7fb9c6f8406f885c5254dfa5755ba9
for f in ibm-plex-sans/IBMPlexSans-Regular.ttf lilex/Lilex-Regular.ttf; do
    mkdir -p "$work/assets/fonts/${f%/*}"
    check_suite font gh api "repos/zed-industries/zed/contents/assets/fonts/$f?ref=$rev" \
        --jq .content | base64 -D > "$work/assets/fonts/$f"
done
check_suite stage python3 -IB "$p/stage.py" "$work" stock gesture overlap both reverse fixed fixed_both fixed_reverse
for a in stock gesture overlap both fixed fixed_both; do
    for b in lib rlib; do
        check_suite "$a-$b" python3 -IB "$p/build.py" "$cache" "$work" "$a" "$b"
    done
    check_suite "$a-unit" python3 -IB "$p/run.py" "$cache" "$work" "$a" lib
    check_suite "$a-other" python3 -IB "$p/run.py" "$cache" "$work" "$a" \
        action_macros eq_hash animation image image_gallery input testing view_example doc
done
check_suite export python3 -IB "$p/collect.py" "$cache" "$work" "$work/export"
check_suite verify python3 -IB "$p/replay.py" "$work/export"
```
