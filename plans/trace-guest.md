# When two writers share stderr

The [arrival study](drain-arrival.md) lost a handful of diagnostic fields.
The [isolated stream test](../scripts/explorer/trace-lines/probe.py) suggested
a mechanism. In fresh guest windows we could see another writer insert a
Metal submission record into a Rust diagnostic, including between the
timestamp and the guard mask. The original guest logs cannot be repaired
from these new observations.

[Window counts](../scripts/explorer/raw/trace-guest/windows.csv) ·
[Action records](../scripts/explorer/raw/trace-guest/events.csv) ·
[First two blocks](../scripts/explorer/raw/trace-guest/first.jsonl) ·
[Final two blocks](../scripts/explorer/raw/trace-guest/second.jsonl) ·
[Checksums](../scripts/explorer/raw/trace-guest/SHA256SUMS)

Both builds used the Rune input-drain candidate with the parallel reader.
The original matched the earlier candidate binary by SHA-256. The
[diagnostic patch](../scripts/explorer/raw/trace-lines/candidate.patch)
formats a complete record before writing it. It changes scratch
instrumentation only. Four balanced blocks each crossed both builds with
8 and 65 ms worker service. Each launch posted two bursts of eight real
clicks. Block −1 is a separate four-window pilot.

| Measured across eight windows per build | Original | Buffered |
| --- | ---: | ---: |
| Actions delivered in order | 128 | 128 |
| Lines with mixed records | 6 | 0 |
| Action chains missing a required field | 1 | 0 |

The missing guard belongs to action 12 in block 2 at 65 ms. It stays
missing. Some mixed lines still contain a complete parseable event.
In block 1 at 65 ms the second mouse-up reached AppKit before the first
dispatch settled. The two actions shared one pacing decision. Replay
separates their press records at the first settlement and checks both
worker requests and results independently. It also checks the native
receipt sequence, job deadlines, trial order and guest hashes.

Host builds overlapped these runs. The archive includes load samples,
the initial unsuccessful VM claim, guest startup retries, pilot and build
warnings including the local Cargo path override. These observations
support using buffered diagnostics in later studies. They provide no
estimate of input latency improvement or guarantee of atomic writes.

## Reproduce

Run `python3 -IB scripts/explorer/trace-guest/replay.py` offline.
For new data start from the [arrival fixture](drain-arrival.md) and its
candidate source and binary. In a scratch copy of the candidate Rune tree
apply the diagnostic patch with `patch -F0 -p1`. Use a local Cargo config
pointing to that copy of crates/rune. The build used
`cargo rustc --config "$work/local.toml" --manifest-path "$work/src/Cargo.toml" --locked --offline -j12 --release -p moonframe-app --no-default-features --features rune --example window_agent -- -C opt-level=1 -C linker="$PWD/scripts/explorer/presentation/clang"`
and a private copy of the previous release cache. Copy the resulting
executable to `$work/buffered`.

Run the following in the repository with a dedicated guest available.
Use a fresh output directory. Finish releases a successfully claimed VM.

```sh
kit=scripts/explorer
code=$kit/trace-guest
python3 -IB "$code/stage.py" "$work/guest" "$work/buffered" > "$out/payload.sha256"
cp "$out/payload.sha256" "$work/guest/"
COPYFILE_DISABLE=1 tar -cf "$work/probes.tar" -C "$work/guest" .
python3 -IB "$code/guest_trace.py" "$work" start
python3 -IB "$code/guest_trace.py" "$work" deploy
for batch in pilot first second; do
    bash "$kit/drain-arrival/batch.sh" "$(cat "$work/folder")" "$out" "$batch"
done
python3 -IB "$code/guest_trace.py" "$work" collect
tar -xzkf "$work/results.tgz" -C "$out"
python3 -IB "$code/guest_trace.py" "$work" finish
```
