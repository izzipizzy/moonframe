# Rune press delivery in a real Moonframe window

16 December 2026 · [Trial rows](../scripts/explorer/drain-window/trials.csv) ·
[Build and replay instructions](../scripts/explorer/raw/drain-window/notes.txt) ·
[Scratch candidate](../scripts/explorer/input-drain/rune.patch)

**The candidate dispatched earlier on all six short clicks. The recordings
do not establish an earlier visible response.** All six candidate restarts
returned Wait with exactly one queued press and zero guard flags. The
shell received the action before the first forwarded tick in every case.
Both tracing flags were off. Every official trial recorded one press,
one shell send and one settle. The first changed capture carried the
next tag after its unchanged predecessor in all 24 launches. Acquisition
followed admission in both builds.

## What changed

Medians in ms from application mouse-up return, except spacing, which
starts at the preceding commit. Each cell contains six fresh launches.

| Hold and build | Wait | Early | Press | Shell send | Changed commit | Spacing | Capture callback | Display label |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Short baseline | 5 | 0 | 21.85 | 22.06 | 22.55 | 33.32 | 37.01 | 49.37 |
| Short candidate | 6 | 6 | 0.90 | 1.13 | 25.39 | 35.64 | 36.48 | 49.14 |
| Long baseline | 0 | 0 | 0.80 | 1.00 | 1.44 | 59.02 | 17.65 | 28.59 |
| Long candidate | 0 | 0 | 0.94 | 1.14 | 1.63 | 62.21 | 14.97 | 27.58 |

Subtracting baseline from candidate within each short block, then taking
the median, gives **−20.91 ms to send, +3.09 ms to commit, −0.98 ms to
callback and −0.31 ms to the display label**. The commit was earlier in
two of six pairs. Four callbacks were earlier. Block 1's baseline
restarted immediately. In the five pairs where both builds waited,
the median differences were −23.59, +0.13, −1.71 and −0.33 ms respectively.
The candidate still waited a median 24.79 ms for frame admission.
The shortest adjacent commit gap was 26.65 ms overall and 31.35 ms on
short candidate clicks, above the guest's 16.67 ms nominal period in
every trial. This directly addresses the compressed spacing seen in
[input restart](input-restart.md) for this workload.

Every long restart returned Now. Candidate sends and commits were
slightly later in all six long pairs (paired medians +0.19 and +0.18 ms).
Long candidate block 3 delivered down and up just 1.43 ms apart at
AppKit despite the requested 55 ms hold. No intervening commit occurred
and the gap reached 294.08 ms. Both short callbacks in block 2 exceeded
82 ms. These observations remain in the results. The largest request
versus up calibration difference was 3.5 µs and the largest within-run
anchor drift 11.5 µs. Host busy time was 53.1% over 47.3 s with a high
one-minute load average (75.9 to 147.0). VM scheduling and the small
sample limit interpretation of differences, particularly below 1 ms.

Keep the patch experimental. Earlier shell dispatch might matter for an
action starting work that can overlap the wait, which this immediate
color change does not test. Measure that case and intervening wake,
provider and visibility changes before considering integration.

## Protocol

Two release builds of Moonframe's window_agent ran the same synthetic Luau
column. One primary action changed the magenta surface to green. The
observer waited 250 ms after finding the marker in each fresh launch,
confirmed the foreground PID and window under the marker, then posted
mouse-down and mouse-up with a requested gap of 12 or 55 ms. Four
pilots preceded six blocks of four launches, with each arm first in
three of the six comparisons for each hold. No OS input went to the host.

Rune reported the actual display opportunity after calling its original
display-link start and opportunity checks. Code 10 means a stopped
link and Wait. The candidate also logged its queue and guard flags,
and marked a successful drain after handler return. Both builds logged
press entry. The compiled hook forwards every start and callback.
No earlier start-error or tick-skip path is present. Each run has its own
profile, no user data, no scene trace and RUNE_PERF=0. The Moonframe
shell log remains enabled in both builds.

The origin is return from application mouse-up. Rust and shell wall
stamps use the guest wall-to-monotonic bracket immediately before the
click request. The AppKit up bracket provides a second calibration.
The Metal stripe identifies the drawable behind the first changed patch.
Spacing compares its software commit to the immediately preceding one.
Display label is ScreenCaptureKit metadata. Callback is observer entry.
Neither measures physical scanout. Logging and the GPU stripe can add
work. Press and guard probes are synchronous and the candidate has two
additional log sites. No uninstrumented arm was measured.

## Reproduction

Run `python3 -IB scripts/explorer/drain-window/report.py` and
`python3 -IB scripts/explorer/drain-window/test_report.py` from the
extracted study kit or checkout. Use `report.py --csv` for all official
rows. The replay includes the pilot checks. The raw directory includes
the interrupted default release link and the successful pair, both
using the same release dependencies and opt-level 1 override for the
final example. The archived launch-memory source was used for both arms.
No app dependency pin or shipping renderer changed.
