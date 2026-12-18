# How an overrun carries into the next click

17 December 2026 · [Guest study](drain-arrival.md) ·
[Replay code](../scripts/explorer/serial_service.py) ·
[Every request](../scripts/explorer/tables/serial-service.csv) ·
[Figure](../scripts/explorer/figures/arrivals.svg)

The guest sent two bursts of eight requests to a serial worker. Within
each burst the target spacing was 45 ms. Could a job finishing 4 ms late
explain a delay much larger than 4 ms?

## Separating inherited delay

Start from the [observed sends](../scripts/explorer/drain-arrival/events.csv).
For each request, the queue wait ends when the previous job publishes.
If that happened before the send, the wait is zero. Add the observed
handoff, actual service time, then publication cost. This reconstructs
all 384 measured finishes and releases in their original windows.

Repeat with exactly 8 or 65 ms of service for every job. Keep sends,
handoffs and publication costs fixed. A shorter job frees the next one
sooner, until a gap in the arrivals absorbs that advantage. A second
[calculation](../scripts/explorer/test_benchmark_archive_stages.py)
arrives at the same answer by carrying forward the smaller of the
previous saving and the observed queue wait.

Average positions eight and sixteen within each window, then take the
median of six windows per condition. Each timing starts at the actual
post. Inherited delay is the measured wait minus the replayed wait.
Own delay is the last job's actual duration beyond its target.
Medians are taken independently, so the columns need not add.

| Rune build | Target, ms | Observed finish, ms | Exact service, ms | Inherited, ms | Own, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Base | 8 | 35.39 | 33.77 | 0 | 2.19 |
| Candidate | 8 | 35.90 | 33.18 | 0 | 2.65 |
| Base | 65 | 284.64 | 250.52 | 29.10 | 4.56 |
| Candidate | 65 | 271.04 | 237.28 | 29.86 | 4.59 |

With the longer target, earlier overruns account for roughly 29 ms at
the burst ends on *both* builds. The median paired candidate change in
observed finish was −14.04 ms. The replay gives −10.50 ms. This is a
sensitivity check. Real changes to service time could also affect
handoffs and later inputs. The first burst already showed earlier
dispatch without taking the early path. Keep that control visible when
describing the candidate. We cannot assign the difference to the patch.

## Four missing diagnostics

All the worker timings survived. Four early actions in the measured
windows lacked one diagnostic each. The guest retained parsed events
only. We cannot recover the missing fields. To test a possible cause,
the [writer experiment](../scripts/explorer/trace-lines/probe.py) ran
two processes sharing one regular file on the host. It used the Rust
guard emitter with a counter and the Metal probe's C logging function.
The two writers each emitted 4,096 records per trial. We alternated the
release order and tested the current and buffered forms four times each.

The [parser](../scripts/explorer/raw/trace-lines/samples.csv) missed
91, 96, 116 and 128 of the original Rust records. It read all 16,384
buffered Rust records and every C record. The [raw streams](../scripts/explorer/raw/trace-lines/)
preserve interleaved lines. This establishes a failure mode under load.
It cannot identify the cause in the original guest or estimate its rate.

For a new probe run use the [diff generator](../scripts/explorer/trace-lines/buffer.py)
after drain-window instrumentation on a private Rune tree. Inspect the
[example patch](../scripts/explorer/raw/trace-lines/candidate.patch).
The stress harness propagates write errors. The scratch patch keeps
diagnostic writes best effort. Check completeness on every new run and
retain the original stream from the synthetic fixture. The candidate diff
applied with zero fuzz in a dry run. Full guest validation remains open.

```sh
kit=scripts/explorer
python3 -IB "$kit/trace-lines/probe.py"
python3 -IB "$kit/trace-lines/probe.py" "$(mktemp -d)"
python3 -IB "$kit/trace-lines/buffer.py" "$WORK/upstream" > "$WORK/logging.patch"
patch -F0 -p1 --dry-run -d "$WORK/upstream" < "$WORK/logging.patch"
```
