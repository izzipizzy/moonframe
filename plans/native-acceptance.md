# Native accessibility, composition and launch

16 December 2026 · [Guest recordings](../scripts/explorer/raw/native-acceptance/) ·
[Harness](../scripts/explorer/native-acceptance/) · [Build details](../scripts/explorer/raw/native-acceptance/build.txt)

**Rune now exposes a disabled Luau button to macOS as a disabled button.**
Both hosts accepted converted Japanese text and delivered exactly one
enabled accessibility press per process. In all 18 measured launches,
the first render began more than 300 ms after the launch request. The
100 ms target was already out of reach by then.

## Why the earlier scan missed the button

The [previous probe](../scripts/explorer/desktop/native.swift) searched once
from the application root for a named button. The [new probe](../scripts/explorer/native-acceptance/probe.swift)
walks each AXWindow, records roles even on non-buttons and asks again after
750 ms. In [six controls](../scripts/explorer/raw/native-acceptance/controls.jsonl)
no first scan found either fixture title. All six repeat scans found both.
GPUI 0.3.0 (`src/window.rs:2054–2080`) queues activation and returns an
initial window node. Rune a8ca769 (`crates/rune/src/a11y/mod.rs:47`)
queues activation, wakes the host and initially leaves a placeholder.
This explains how a single scan can miss both controls. The different root
also changed coverage. A delay alone is no guarantee. In the Rune pilot the
first scan found no window and the repeat still lacked labels. Both appeared
in the later action scans.

There was a second problem. Rune infers a button from a press handler
(`crates/rune/src/a11y/roles.rs:113`). Moonframe removed that handler on
disabled buttons and only dimmed the element. The [adapter](../crates/moonframe-rune/src/render/leaves.rs#L233)
now gives it an explicit button role and disabled state while retaining
the dimming and withholding the handler. The [regression test](../crates/moonframe-rune/src/tests/button_access.rs)
failed with Group before the change. It now checks the role, disabled
state, available action and Luau counter after each AccessKit click.

| Native AX result, two fresh processes per build | Blocked sample | Press advertised | Blocked receipts | Allowed receipts |
| --- | --- | --- | ---: | ---: |
| GPUI | AXButton disabled | No | 0/2 | 2/2 |
| Rune baseline | AXGroup enabled | No | No button to press | 2/2 |
| Rune fixed | AXButton disabled | No | 0/2 | 2/2 |

Every allowed node was an enabled AXButton advertising AXPress. The driver
also attempted AXPress on each disabled **button**. macOS returned success
(0) for both kinds of press. Only the allowed message reached the
[Luau update](../scripts/explorer/native-acceptance/main.luau) and its
[process recorder](../scripts/explorer/native-acceptance/worker.py).
The disabled attempt preceded the enabled one by at least 500 ms. The
driver waited another second in total before reading receipts. This is a
bounded delivery check. OS return codes alone would have been misleading.

## Native input

The same focused ui.input received real guest keyboard events without
a click. Each process reported edits `a`, `aé`, `a`, then empty, from
A, Option-E E and two deletes. Selecting Japanese directly failed with
status −50 on both [pilots](../scripts/explorer/raw/native-acceptance/pilot.jsonl).
The final probe temporarily enabled the Kotoeri RomajiTyping parent,
selected Japanese and typed K A N J I, Space, Return, Return. It restored
US input and verified the original enabled source set in every completed
Japanese run.

* All six main runs reported one converted edit, 漢字 or 感じ. None
  forwarded intermediate Latin letters to Luau. Two edits arrived before
  the second Return and were followed by a matching submit. In the other
  four the edit arrived after the second Return and there was no separate
  submit. The step names `commit` and `submit` describe intended key
  positions. The IME can still be choosing a candidate.
* In a [separate control](../scripts/explorer/raw/native-acceptance/return-wait.jsonl)
  all three builds reported a matching submit during the second Japanese
  Return interval and another during the added US Return interval.
  The first attempt stopped at the foreground guard on the second process.
  [Its GPUI row](../scripts/explorer/raw/native-acceptance/return.jsonl)
  stays separate. The retry waited four seconds before inspection.
* Times are provider receipts, with transport delay. Neither marked ranges,
  the candidate panel, accessibility focus traversal nor VoiceOver was
  observed. There is no evidence here that a renderer lost a Return.
  [Guest warnings](../scripts/explorer/raw/native-acceptance/return-wait.log)
  include IMKCFRunLoopWakeUpReliable messaging errors during conversion.

## Fresh process to first guest marker

[Raw launches](../scripts/explorer/raw/native-acceptance/launch.jsonl) ·
[Distributions in µs](../scripts/explorer/native-acceptance/startup.csv)

Six permutations of the three builds, one process per slot. Values are
independent medians in ms, with the full range of observed totals.

| Build | Spawn call | Start to first build | First build | Built to marker | Start to marker | Total range |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GPUI | 2.58 | 320.94 | 0.051 | 110.51 | 430.36 | 404.60–919.31 |
| Rune | 2.63 | 459.01 | 0.053 | 73.71 | 532.76 | 505.56–839.13 |
| Rune fixed | 2.33 | 463.31 | 0.038 | 65.54 | 521.78 | 491.16–637.30 |

The spawn call is part of start to first build. The pre-build interval
includes process loading, framework, app and window setup. The traces
cannot divide it further. The first build brackets element construction
in [GPUI](../crates/moonframe/src/app/view.rs#L18) and
[Rune](../crates/moonframe-rune/src/lib.rs#L828). The residual includes
layout, possible further builds, scheduling and capture. Rune's first
[drawn frame hook](../crates/moonframe-rune/src/launch.rs#L390) occurred
at a median 490.97 ms baseline and 488.62 ms fixed. No matching GPUI
submission hook was recorded.

The [driver](../scripts/explorer/native-acceptance/run_native.py) replaces
the controls and provider with one magenta Luau column. A running
[ScreenCaptureKit observer](../scripts/explorer/presentation/marker.swift)
first requires the marker to be absent. Total uses monotonic microseconds
from just before process creation to the first matching display timestamp.
The clock brackets surrounding epoch samples were at most 65 µs wide.
Within-run offset drift was at most 25.5 µs. Display timestamps were
0.245–12.031 ms ahead of callback observation. This measures sampled
guest output. It does not establish physical scanout, settled content,
input readiness or 120 Hz. Binaries were hashed before launch, caches
were warm, interaction tracing was enabled and concurrent host builds
could affect tails. The marker contains no button. These launch numbers
cannot establish a speed effect from the accessibility patch.

After one second from callback the driver measured another 1.002–1.010 s
without input. Every run recorded zero app builds there. Both Rune arms
also recorded zero drawn submissions. GPUI idle frame counts and other
background work remain unknown. The two launch pilots are excluded.

## Reproduce

Use fresh output paths. Commands below omit the surrounding Sheprd rail
and timeout wrappers. Each release command was bounded to 270 seconds.
The [manifest](../scripts/explorer/raw/native-acceptance/host.sha256)
identifies the three arm64 binaries. Only the Rune adapter file differs
in the third build. The checkout supplied the same toolbox to all arms,
including one extra guard_input line in an unused tabs demo as recorded
in build.txt. The binaries use the isolated source archive.

```sh
set -eu
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
mkdir -p target/native-src target/native16
git archive e4a2ea224f31ee6ccb6dd7cf11b6025b5cb7eed4 | tar -xf - -C target/native-src
set -- --manifest-path target/native-src/Cargo.toml --target-dir "$PWD/target" --locked --offline --release -p moonframe-app --no-default-features
cargo build "$@" --features gpui,messaging --example window_agent
cp target/release/examples/window_agent target/native16/gpui
cargo rustc "$@" --features rune --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp target/release/examples/window_agent target/native16/rune
patch target/native-src/crates/moonframe-rune/src/render/leaves.rs < scripts/explorer/native-acceptance/button.patch
cargo rustc "$@" --features rune --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp target/release/examples/window_agent target/native16/rune-fixed
bash scripts/explorer/native-acceptance/stage.sh target/native16
patch -o target/native16/pilot.swift target/native16/probe.swift < scripts/explorer/native-acceptance/pilot.patch
cp scripts/explorer/native-acceptance/return.sh target/native16/
```

Transfer the private stage to an authorized, isolated macOS guest with
existing AX, post-event and display permissions, US keyboard and one
1280 × 720 point display. Run only there. The captured run used
`sheprd machine exec moonframe-cast --timeout 220` from a reserved VM
session, one batch at a time. The probe checks VirtualMac, trust, post
access and foreground PID before input. The guest was cleaned, suspended
and released. Keep output separate from published samples.

```sh
set -eu
swiftc -O -parse-as-library marker.swift -o marker
for host in gpui rune rune-fixed; do "./$host" --no-user --check; done
swiftc -O pilot.swift -o probe
python3 -B run_native.py gpui rune > pilot.jsonl
swiftc -O probe.swift -o probe
python3 -B run_native.py rune-fixed > ime-pilot.jsonl
python3 -B run_native.py --launch gpui rune > launch-pilot.jsonl
python3 -B run_native.py gpui rune rune-fixed rune-fixed rune gpui > controls.jsonl
python3 -B run_native.py --launch gpui rune rune-fixed gpui rune-fixed rune rune gpui rune-fixed rune rune-fixed gpui rune-fixed gpui rune rune-fixed rune gpui > launch.jsonl
shasum -a 256 gpui rune rune-fixed app/main.luau app/providers/gate/* run_native.py probe.swift marker.swift measure.py probe marker > guest.sha256
```

Run the Return control separately. Keep partial output on any guard
failure. After verifying the guest is still reserved and the keyboard
restored, the longer-wait repeat uses the files generated by return.sh.

```sh
sh return.sh > return.jsonl
sed 's/time.sleep(1.5)/time.sleep(4)/' run_return.py > run_wait.py
shasum -a 256 return.sh return.swift run_return.py run_wait.py probe-return > return.sha256
python3 -B run_wait.py gpui rune rune-fixed > return-wait.jsonl 2> return-wait.log
```

Local verification of the preserved samples and adapter follows.
The offline tests check the original series including failures and order.
A new run can yield different Japanese candidates or activation timing.

```sh
python3 -B scripts/explorer/native-acceptance/test_native.py -v
python3 -B scripts/explorer/native-acceptance/startup.py
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked --offline -p moonframe-rune --lib tests::button_access:: -- --nocapture
```
