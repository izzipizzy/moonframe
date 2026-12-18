"""Reconstruct each owner, phase and timing pool without a Rust checkout."""
import argparse
import difflib
import gzip
import json
from pathlib import Path
import re
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect import DIR, ENTRY, MAIN, SHARED, sha, sequence
from instrument import probes, INSTRUMENTED, PARALLEL
from stage import HERE, CAP, JOB
sys.path.insert(0, str(HERE.parent / "review-scale"))
from verify import parse, table

PHASES = ["stale", "apply", "undo"]
STAGES = ["setup", "luau", "read"]
METRICS = ["capture", "replay", "complete", "reply", "baseline", "candidate", "predicate",
           "pairs", "disposal"] + [side + "_" + m for side in ["baseline", "candidate"] for m in STAGES]
INDEX = ["case", "arm", "run", "phase"]
OWNERS = ["first", "second", "third", "fourth"]


def load(directory=DIR):
    header, *events = [json.loads(row) for row in (directory / "runs.jsonl").read_text().splitlines()]
    inputs = json.loads(gzip.decompress((directory / "sources.json.gz").read_bytes()))
    return header, events, inputs


def verify_inputs(header, inputs):
    assert header["test"] == ENTRY and re.fullmatch("[a-f0-9]{64}", header["binary"])
    assert header["inputs"] == {k: sha(v.encode()) for k, v in inputs.items()}
    assert set(inputs) >= set(SHARED)
    assert inputs["worker.rs"] == (HERE / "worker.rs").read_text()
    patch = ""
    for key in [JOB, PARALLEL, CAP + "/edit/library/tests.rs"]:
        old = inputs["base/" + key]
        new = inputs["clean/" + key]
        patch += "".join(difflib.unified_diff(old.splitlines(True), new.splitlines(True),
                                             "a/" + key if old else "/dev/null", "b/" + key))
    assert patch == inputs["candidate.patch"] == (HERE / "candidate.patch").read_text()
    assert probes({k: inputs["clean/" + k] for k in INSTRUMENTED}) == {
        k: inputs["probe/" + k] for k in INSTRUMENTED}


def preview(part, timing, key):
    case, arm, launch, phase = key
    count = int(case.split("-")[-1])
    assert part.startswith(arm + " release")
    stages = re.findall(r"draw_stage (\w+) ThreadId\((\d+)\) (\d+) (\[.*?\]) (\d+) (\[.*?\])", part)
    assert sorted(s[0] for s in stages) == sorted(OWNERS[:count])
    stamp, = re.findall(r"predicate_stage (\d+) (\d+) (\d+)", part)
    pairs, predicate, post = map(int, stamp)
    assert 0 < predicate <= post and 0 < pairs
    capture, _, _, replay, complete, reply = timing[-6:]
    assert replay >= (pairs + post) / 1000
    threads = {}
    totals = [0, 0]
    components = [[0] * 3 for _ in range(2)]
    details = []
    for owner, thread, base, old, candidate, new in stages:
        nums = [int(base), int(candidate)]
        clocks = [json.loads(old), json.loads(new)]
        threads.setdefault(thread, []).append(owner)
        out = [*key, owner, thread]
        for i, (total, values) in enumerate(zip(nums, clocks, strict=True)):
            setup, luau, read, hits, misses = values
            assert total >= setup + luau + read and min(setup, luau, read) > 0
            assert min(hits, misses) >= 0 and hits + misses > 0
            totals[i] += total
            for k, v in enumerate(values[:3]):
                components[i][k] += v
            out += [t / 1000 for t in (total, setup, luau, read)] + [hits, misses]
        details.append(out)
    groups = list(threads.values())
    if arm == "paired" and count == 4:
        assert sorted(groups) == sorted([OWNERS[:2], OWNERS[2:]])
    else:
        assert groups == [OWNERS[:count]]
    assert sum(totals) <= len(groups) * pairs
    work = [*totals, predicate, pairs, post - predicate, *components[0], *components[1]]
    return [*key, capture, replay, complete, reply, *(t / 1000 for t in work)], details


def summary(rows):
    result = []
    for arm in ("serial", "paired"):
        for i, name in enumerate(METRICS, len(INDEX)):
            pool = [s[i] for s in rows if s[1] == arm]
            result.append([arm, name, len(pool), median(pool), min(pool), max(pool)])
    return table(["arm", "metric", "n", "median_us", "min_us", "max_us"], result)


def regenerate(header, events, inputs):
    verify_inputs(header, inputs)
    main, controls, owners, processes = [], [], [], []
    for event, key in zip(events, sequence(), strict=True):
        case, n, arm = key
        assert (event["case"], event["run"], event["arm"]) == key
        assert event["elapsed_s"] > 0
        text = event["output"]
        assert "test replay_stages ... " in text
        for load_avg in (event["start_load"], event["end_load"]):
            assert len(load_avg) == 3 and min(load_avg) >= 0
        rss, = re.findall(r"(\d+)\s+maximum resident set size", text)
        footprint, = re.findall(r"(\d+)\s+peak memory footprint", text)
        cpu, = re.findall(r"([.\d]+) real\s+([.\d]+) user\s+([.\d]+) sys", text)
        assert min(int(rss), int(footprint)) > 0
        processes.append([case, arm, n, event["elapsed_s"], *cpu[1:], rss, footprint,
                          *event["start_load"], *event["end_load"]])
        timings = parse(event, "worker", arm)
        parts = text.split("replay_mode ")[1:]
        for phase, part, timing in zip(PHASES, parts, timings, strict=True):
            assert part.count("predicate_stage ") == part.count("review_timing ") == 1
            row, detail = preview(part, timing, [case, arm, n, phase])
            (main if case == MAIN else controls).append(row)
            owners.extend(detail)
    columns = INDEX + [key + "_us" for key in METRICS]
    owner_columns = INDEX + ["owner", "thread"] + [
        side + "_" + metric for side in ["baseline", "candidate"]
        for metric in ["total_us", "setup_us", "luau_us", "read_us", "hits", "misses"]]
    return {
        "samples.csv": table(columns, main),
        "controls.csv": table(columns, controls),
        "summary.csv": summary(main),
        "draws.csv": table(owner_columns, owners),
        "processes.csv": table(["case", "arm", "run", "elapsed_s", "user_s", "sys_s",
                                "max_rss_bytes", "footprint_bytes", "start_1m", "start_5m",
                                "start_15m", "end_1m", "end_5m", "end_15m"], processes),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--directory", type=Path, default=DIR)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    for name, contents in regenerate(*load(args.directory)).items():
        path = args.directory / name
        if args.write:
            with path.open("x") as out:
                out.write(contents)
        else:
            assert path.read_text() == contents
        print(name, len(contents.splitlines()) - 1, "rows verified")


if __name__ == "__main__":
    main()
