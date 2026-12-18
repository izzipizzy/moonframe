# Rune queued action identity

17 December 2026 · [Windows](../scripts/explorer/drain-identity/trials.csv) ·
[Clicks](../scripts/explorer/drain-identity/events.csv) ·
[Every guard](../scripts/explorer/drain-identity/guards.csv) ·
[Procedure and attempts](../scripts/explorer/raw/drain-identity/notes.txt) ·
[Scratch probe](../scripts/explorer/raw/drain-identity/instrument.patch)

**All 17 two-entry queues with clear flags held a primary press followed by
hover.** In each case the actions carried different Rune input timestamps.
AppKit had returned from exactly one tagged move after mouse-up and before
the guard, the first step toward the next target. All 17 came from the
motion condition. The [prior study](drain-control.md) recorded only queue
length and flags, so the identities apply to this repeat.

## Which inputs reached the guard?

Four balanced blocks each contained four fresh Moonframe windows. Each
window received two bursts of eight clicks on distinct Luau targets with
12 ms holds. Between targets the driver either posted four tagged moves or
kept the same sleeps and actor calls with posting disabled. Both conditions
changed click location. The real serial provider used the same precomputed
ranking and minimum service duration as before.

Each row covers 64 releases. Wait counts the first pacing decision after
application mouse-up returning Wait with a stopped link. Early counts
successful candidate drains. The last two columns are pooled medians in
milliseconds from that return to shell send and worker finish.

| Explicit moves | Service ms | Wait | Early | Press then Hover | Physical then Press | Send | Finish |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Off | 8 | 28 | 28 | 0 | 0 | 1.68 | 12.99 |
| On | 8 | 14 | 6 | 7 | 1 | 8.54 | 19.09 |
| Off | 65 | 17 | 17 | 0 | 0 | 4.63 | 169.07 |
| On | 65 | 11 | 1 | 10 | 0 | 9.08 | 170.36 |

Of 256 clicks, 186 took other first decisions. Of 70 restart waits, all 52
eligible single presses drained early. All 18 pairs waited. The exception
to the common order was block 0, 8 ms, motion, click 9. It had
`Physical:S,PressPrimary:D`, mask 512 (first item was not a primary
press), no intervening tagged motion and matching execution order.
The probe omitted payloads, so the physical subtype is unknown.

The 362 guard snapshots include empty queues and activity outside click
dispatch. Two additional pairs outside the release joins were
`Hover:S,Physical:D` and `Physical:N,Ime:N`. One rejected single hover
between bursts lacked a corresponding pace record. Replay retains it as
`unpaired=1`, checks its position and excludes it from the press pairing
check. Four pilot windows also completed with 64 ordered clicks and six
clear pairs of the same press then hover form. Pilots are separate.

## From mouse-up to service

The [replay](../scripts/explorer/drain-identity/report.py) matches posted
lane, application and window receipts, Rune primary action entry, shell
send, worker ticket, sequence, query and ranked result. It selects the
guard between the corresponding application up return and primary action
entry. S denotes the first stamp or its equal, D a distinct stamp and N
an absent stamp. The next two typed `run_action` entries matched the two
queued names for all 18 pairs. This compares order without persistent
action IDs.

In the 17 clear pairs, relative to application up return, the first tagged
move returned at 0.354–1.069 ms and the guard ran at 0.552–1.877 ms.
Primary action entry followed at 16.298–28.032 ms. Shell send occurred
inside that dispatch and before hover entry in every case. The serial
worker began service at 17.140–171.163 ms and finished at
28.285–242.067 ms. Outstanding work can delay service after send.

In pinned Rune, `runtime/input/hover.rs` queues `Action::Hover` on a
changed target with a path. In `runtime/input/action.rs` dispatch can
return false when there is no hover handler. Entry does not establish a
Luau hover callback or identify a specific CGEvent as the source.
Keep the one-item guard. A useful upstream test would exercise a press
that removes or replaces the next hover target with a live handler and
compare normal dispatch order, target lifetime and transaction boundaries
before considering a broader drain.

## Coverage and limits

- All 256 worker requests and replies arrived once in order. The final
  ScreenCaptureKit marker settled green in all 16 windows. AppKit recorded
  253 of 480 posted move tags at both application and window levels.
  No observed application tags repeated, reversed or fell outside their
  inter-click interval. Missing tags cannot establish where motion was lost.
- Across 16.114 seconds of idle observation, no display-link callbacks,
  pacing polls or tracked Metal commits occurred. The shortest active
  commit gap was 10.947 ms. Software commits and guest samples do not
  establish physical display cadence.
- The private release candidate used Moonframe 3315d225 plus the
  [window study](drain-window.md) changes and Rune a8ca769b with the
  existing [input drain](input-drain.md). Only diagnostic output changed
  in scratch. No guard or display-link bypass. The independent AppKit
  clock check differed from the guest wall-to-monotonic offset by at most
  3.5 µs. Host builds ran concurrently. Mean busy fractions were 36.3%
  and 38.7% across the two official batches. Instrumentation adds
  formatting and stderr writes. This candidate-only experiment measures
  identity and order and cannot establish a speedup.
- [Offline tests](../scripts/explorer/drain-identity/test_report.py)
  validate the pilot, raw hashes, joins and all three CSV reconstructions.
  `runpy.run_path` on `report.py` exposes `groups()`, `trials()`,
  `events()` and `guards()` from any working directory.
