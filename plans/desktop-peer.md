# Input while a second Moonframe window waits

[Raw samples](../scripts/explorer/raw/desktop-peer/) ·
[Guest driver](../scripts/explorer/desktop-peer/series.py) ·
[Offline validation](../scripts/explorer/desktop-peer/peer_report.py)

16 December 2026. **Both release hosts changed the foreground list on
all 24 clicks while a second window in the same process waited on its
provider.** All 24 control clicks completed too. The four blocked requests
remained outstanding for 8.50–13.39 s. Each peer acknowledged completion
after release. In all four blocked launches the covered peer still sampled
blue at the last check, 0.804–1.749 s after observed acknowledgement.
Controls were yellow before focus switched and stayed yellow. We verified
message recovery only. A stale capture and a deferred redraw are both
possible. A [separate experiment](desktop-reveal.md) brought the peer
back into view on both hosts.

## Guest compositor observations

| Active inspection | First median / max, ms | Near median / max, ms |
| --- | ---: | ---: |
| GPUI done | 54.6595 / 390.110 | 54.6595 / 390.110 |
| GPUI blocked | 56.838 / 103.702 | 56.838 / 103.702 |
| Rune done | 37.1885 / 51.148 | 354.055 / 417.814 |
| Rune blocked | 31.7085 / 82.211 | 352.4425 / 398.877 |

Two launches per arm, six clicks each. Keep the first click in the raw
record and use clicks 2–6 here. With ten warm observations, nearest-rank
p95 and p99 both equal the maximum. Pair by renderer, order variant and
click position. Blocked minus done first-change median (range) was
−11.074 ms (−286.408 to +42.599) on GPUI and −2.713 ms (−14.377 to
+42.367) on Rune. The last GPUI control click in variant 1 took 390.110 ms
and its initial click took 317.292 ms. Keep both. The spread across just
two launches precludes a reliable speed or tail comparison. No physical
display rate or OS-thread isolation follows from this result. Seven of
144 revision-guarded explanations returned stale. The remaining 137
matched their queries on selected state. Each final run passed the first
pre-pick focus check. Each Rune launch logged two menu ownership warnings.

[Variant 1](../scripts/explorer/raw/desktop-peer/second.jsonl) ran Rune
blocked, Rune done, GPUI blocked, GPUI done.
[Variant 0](../scripts/explorer/raw/desktop-peer/first.jsonl) reversed that
order. Exclude [pilot 3](../scripts/explorer/raw/desktop-peer/pilot3.jsonl)
and the [partial run](../scripts/explorer/raw/desktop-peer/partial.jsonl).
Pilot 3 finished one GPUI click before Rune returned waiting on pick.
The partial run completed three launches before Rune failed the foreground
check. Calibration also found an extra 500-point GPUI surface, a covered
peer that remained blue, and a proposed setup click that overlapped
the peer and was refused. The final driver validates main and peer widths,
uses an uncovered point and allows up to three focus checks before timing.

## Scope

Use the [same pinned binaries](desktop-responsiveness.md#reproduce)
from 6df26c21. Both hosts support `app:window` in this release. GPUI
[opens the mod](../crates/moonframe/src/app/windows.rs#L108) in the same
app and Rune [shares its workspace](../crates/moonframe-rune/src/windows.rs#L240).
In this test the Inbox no longer subscribes to the gate. The new
[peer mod](../scripts/explorer/desktop-peer/peer.luau) opens its own
320-point window, requests work, renders blue while waiting and changes
its state to done on completion. Its view requests yellow. The same
process provider and FIFO serve both conditions. Only the worker process
waits on the FIFO. The shared UI event loop is never deliberately frozen.

The [Swift observer](../scripts/explorer/desktop-peer/peer.swift) requires
the foreground PID and matches two distinct normal-layer windows belonging
to that PID by width. It records window IDs, relative order and just the
center RGB from a window-specific ScreenCaptureKit snapshot. The windows
overlap. The peer is behind the Inbox during input and may be fully covered.
Sampling a covered window can return old content. No claim about the
peer's visible pixels follows from receiving an acknowledgement.

Snapshot order in each launch is opening, just before raising the Inbox,
before the timed series, after it, and after the final wait. When needed
a guarded row 3 click at x=400 brings the Inbox forward. Extra focus samples
precede the Inspect and pick sequence. The first two setup clicks in the
original picker then use the second and first rows. Each timed click
includes three active query and explain pairs. Keep the
[first and near color definitions](desktop-responsiveness.md#clocks-and-limitations).
For done, release after opening and confirm the reply before raising.
For blocked, release only after the post-series snapshot. The driver waits
for the peer's acknowledgement and samples again after 700 ms.
No new startup, idle, OS keyboard or physical refresh test is implied.

## Reproduce

Copy the original private desktop staging directory before changing it.
Start from that study's pinned stage with the two executables. These
commands run on the host from the repository root.

```sh
cp -R target/desktop16 target/peer16
bash scripts/explorer/desktop-peer/prepare.sh target/peer16
(cd target/peer16 && shasum -a 256 -c ../../scripts/explorer/raw/desktop-peer/builds.sha256)
```

Transfer just the new stage to an empty private directory on the same
reserved and already authorized 1280 × 720 point 2× VirtualMac. **Guest
only. Posts real mouse events.** Keep each run's stderr and stop on error.

```sh
set -eC
swiftc -O -parse-as-library -D PIXEL -D PICK marker.swift trace.swift -o pick
swiftc -O -parse-as-library peer.swift -o peer
./gpui --no-user --check
./rune --no-user --check
python3 -B series.py 1 > second.jsonl
python3 -B series.py 0 > first.jsonl
```

Names identify the order variant. Variant 1 ran first, then variant 0.
Copy out to a new location, verify hashes and remove guest staging.
Replay the archived samples offline with these commands.

```sh
python3 -B scripts/explorer/desktop-peer/peer_report.py
python3 -B -m unittest discover -s scripts/explorer/desktop-peer -v
```
