# Does the peer show completion when revealed?

**Yes on GPUI and Rune.** In the [matched block](../scripts/explorer/raw/desktop-reveal/paired.jsonl)
the covered peer still sampled blue after acknowledging the blocked
request. Raising that same window gave yellow (255, 255, 0) in both
guest display samples and the subsequent window capture. The done
controls were yellow before and after reveal. The separate
[one-click pilots](../scripts/explorer/raw/desktop-reveal/pilot.jsonl)
also went from blue to yellow on both hosts.

| Host | Completion | Covered after ack | First display capture interval (ms) | Second interval (ms) | Display colors |
| --- | --- | --- | ---: | ---: | --- |
| GPUI | Before covering | Yellow | 267.577–312.367 | 1098.811–1120.179 | Yellow twice |
| GPUI | While covered | Blue | 256.782–298.041 | 1058.809–1077.615 | Yellow twice |
| Rune | Before covering | Yellow | 267.696–311.229 | 1082.121–1104.558 | Yellow twice |
| Rune | While covered | Blue | 267.784–331.712 | 1145.195–1384.061 | Yellow twice |

Intervals run from the first check that found the peer in front to the
start and end of each capture call. They bound observation work only.
This answers the [earlier recovery question](desktop-peer.md) for the
new runs. It cannot establish whether the earlier blue samples reflected
a deferred paint or stale capture, what the very first revealed frame
showed, exact recovery latency, or physical presentation.

## Method

16 December 2026, same authorized VirtualMac, same [release builds and
fixture](../scripts/explorer/raw/desktop-reveal/builds.sha256) at 6df26c21.
One launch per cell, in table order. The same active two-window protocol
ran six clicks per launch. All 24 clicks passed. One of 72 explanations
returned stale in the GPUI done arm. Rune logged the native menu ownership
warning twice per launch. This small check concerns recovery only.

After the covered observation, the [guest observer](../scripts/explorer/desktop-reveal/reveal.swift)
required the main window to own the peer center, raised the titled peer
with AXRaise, then checked the same peer ID at that point before and after
each display capture. All six launches used AXRaise. The keyboard fallback
was unused. Only the center RGB left the display capture. The follow-up
window snapshot checks that both IDs and the PID persisted.
Raw `reveal.samples` rows contain capture start and end in guest monotonic
microseconds, peer window ID and RGB. The prior study remains unchanged.

## Reproduce

Follow [peer preparation](desktop-peer.md#reproduce) through creation of
the private two-window stage. From the repository root run
`python3 -B scripts/explorer/desktop-reveal/prepare.py target/peer16`.
Transfer the stage to the reserved guest. **Guest only, posts real input.**
Use the same display and pre-authorized permissions.

```sh
set -eC
swiftc -O -parse-as-library -D PIXEL -D PICK marker.swift trace.swift -o pick
swiftc -O -parse-as-library peer.swift -o peer
swiftc -O -parse-as-library reveal.swift -o reveal
./gpui --no-user --check
./rune --no-user --check
python3 -B recovery.py -1 > pilot.jsonl
python3 -B recovery.py 0 > paired.jsonl
shasum -a 256 gpui rune app/mods/inbox/main.luau app/mods/peer/main.luau app/providers/gate/worker.py series.py peer.swift reveal.swift recovery.py pick peer reveal > builds.sha256
```

Save new runs separately, verify hashes, remove staging and release the VM.
Replay this archive offline from the repository root with
`python3 -B scripts/explorer/desktop-reveal/verify_recovery.py -v`.
It imports the original peer validator and checks that a blue display sample
or replacement window fails validation.
