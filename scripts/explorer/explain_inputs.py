"""Run a scoped explanation session and compare two debug explain_input_cost executables."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess


def collect(binary, app, grant):
    options = ["--inspect", "--app", str(app), "--owner", "shell", *grant]
    exchanges = []
    with subprocess.Popen([binary, *options], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as host:
        def ask(**request):
            print(json.dumps(request), file=host.stdin, flush=True)
            response = json.loads(host.stdout.readline())
            exchanges.append({"request": request, "response": response})
            return response

        for tab in ["api", "docs"]:
            target = dict(owner="shell", action="demo.close", id=tab)
            revision = ask(method="query", **target)["revision"]
            assert ask(method="query", **{**target, "owner": "other"})["error"]["code"] == "unauthorized"
            request = dict(method="explain", **target, revision=revision)
            reply = ask(**request)
            if grant and tab == "api":
                assert reply["declared"]["availability_input"] == dict(
                    name="pinned", value=True, revision=revision, source="guard_argument"
                )
                assert "other_availability_inputs" in reply["unknown"]
            else:
                assert "availability_inputs" in reply["unknown"]
                assert "pinned" not in json.dumps(reply)
            assert ask(**request, guard_input="pinned")["error"]["code"] == "invalid_request"
            assert ask(**{**request, "revision": "old"})["error"]["code"] == "stale"
        assert ask(method="capture", owner="shell", revision=revision)["error"]["code"] == "capture_disabled"
        assert ask(method="invoke", **target, revision=revision)["error"]["code"] == "unauthorized"
        host.stdin.close()
        assert host.wait(timeout=10) == 0
    return dict(options=options, exchanges=exchanges)


def compare(before, after, inputs):
    binaries = {"before": before, "after": after}
    digests = {key: hashlib.sha256(path.read_bytes()).hexdigest() for key, path in binaries.items()}
    assert digests["before"] != digests["after"]
    runs = []
    for pair in range(6):
        for key in (["before", "after"] if pair % 2 == 0 else ["after", "before"]):
            output = subprocess.check_output(
                [binaries[key], "--nocapture", "--test-threads=1"], timeout=15, text=True
            )
            samples = [json.loads(line[8:]) for line in output.splitlines() if line.startswith("SAMPLES ")]
            assert [s["opt_in"] for s in samples] == [False, True]
            runs.append(dict(pair=pair, build=key, samples=samples))
    summary = []
    for opt_in in [False, True]:
        for field in ["draw_ns", "query_explain_ns"]:
            stats = dict(opt_in=opt_in, stage=field)
            medians = {}
            for key in binaries:
                rows = [r["samples"][int(opt_in)][field] for r in runs if r["build"] == key]
                values = sorted(x for row in rows for x in row)
                medians[key] = [statistics.median(row) for row in rows]
                stats[key] = dict(count=len(values), p50=statistics.median(values),
                                  p95=values[math.ceil(.95 * len(values)) - 1])
            deltas = [b - a for a, b in zip(medians["before"], medians["after"])]
            stats.update(paired_deltas=deltas, paired_median=statistics.median(deltas))
            summary.append(stats)
    print(json.dumps(summary, indent=2))
    output = subprocess.check_output(
        [inputs, "repeated_inspection_is_read_only", "--nocapture"], timeout=15, text=True
    )
    reads, = [json.loads(line[6:]) for line in output.splitlines() if line.startswith("READS ")]
    digests["inputs"] = hashlib.sha256(inputs.read_bytes()).hexdigest()
    print({key: statistics.median(times) for key, times in reads.items()})
    return dict(sha256=digests, summary=summary, runs=runs, demo_reads=reads)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="New JSON file. Existing evidence is never replaced.")
    parser.add_argument("--session", type=Path, nargs=2, metavar=("ACTIONS", "APP"))
    parser.add_argument("--cost", type=Path, nargs=3, metavar=("BEFORE", "AFTER", "INPUTS"))
    args = parser.parse_args()
    if args.session and not args.cost:
        data = [collect(*args.session, grant) for grant in [[], ["--guard-input", "demo.close", "api", "pinned"]]]
    elif args.cost and not args.session:
        data = compare(*args.cost)
    else:
        parser.error("choose --session or --cost")
    with args.out.open("x") as out:
        json.dump(data, out, indent=2 if args.session else None)
        out.write("\n")


if __name__ == "__main__":
    main()
