"""Verify serial review evidence and regenerate six timing tables from the ZIP."""
import argparse
import json
from pathlib import Path
import re
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from serial import (ARMS, BINARIES, DIR, ENTRY, FIELDS, FILES, HERE, MAIN, PATCH,
                    SHARED, TEST, diff, probes, sequence, sha, version)
from report import INDEX, PHASES, METRICS, preview, parse, table

EXTRA = ["read", "fields", "tables"]
BASIC = METRICS[:4]
FULL = METRICS + EXTRA
PROFILE = "profile"


def load(directory=DIR):
    header, *events = map(json.loads, (directory / "runs.jsonl").read_text().splitlines())
    return header, events, version(directory, "sources.json.gz")


def verify_inputs(header, inputs):
    assert header["test"] == ENTRY
    assert set(header["binaries"]) == set(BINARIES)
    hashes = set(header["binaries"].values())
    assert len(hashes) == len(BINARIES) and all(re.fullmatch("[a-f0-9]{64}", h) for h in hashes)
    assert header["inputs"] == {k: sha(v.encode()) for k, v in inputs.items()}
    assert set(inputs) >= set(SHARED)
    assert inputs[TEST] == (HERE.parent / "replay-stages/worker.rs").read_text()
    assert inputs["candidate.patch"] == PATCH.read_text() == diff(
        inputs["baseline/" + FIELDS], inputs["candidate/" + FIELDS])
    for arm in ARMS:
        files = {k: inputs[arm + "/" + k if k == FIELDS else k] for k in FILES}
        assert probes(files, arm) == {k: inputs[arm + "/probe/" + k] for k in FILES}


def checked_preview(part, timing, key):
    # The first five counters and all enclosing clocks match replay-stages.
    extra = []

    def split(match):
        setup, view, read, hits, misses, fields, count = json.loads(match[0])
        assert read >= fields > 0 and count > 0
        extra.append((read, fields, count))
        return json.dumps([setup, view, read, hits, misses])

    base = re.sub(r"\[\d+(?:, \d+){6}\]", split, part)
    row, details = preview(base, timing, key)
    assert len(extra) == 2 * len(details)
    stages = []
    for i, owner in enumerate(details):
        original, changed = extra[2*i:2*i+2]
        assert original[-1] == changed[-1]
        stages.append(owner + [original[1]/1000, changed[1]/1000, original[-1], changed[-1]])
    read, fields, count = map(sum, zip(*extra, strict=True))
    return row + [read/1000, fields/1000, count], stages


def columns(names):
    return INDEX + [m + "_us" if m != "tables" else m for m in names]


def regenerate(header, events, inputs):
    verify_inputs(header, inputs)
    processes, draws, samples, clean, controls = [], [], [], [], []
    counts = {}
    for event, key in zip(events, sequence(), strict=True):
        case, n, arm, profile = key
        assert (event["case"], event["run"], event["arm"], event["profile"]) == key
        binary = arm if profile == PROFILE else "clean-" + arm
        assert event["binary"] == header["binaries"][binary]
        assert event["elapsed_s"] > 0
        text = event["output"]
        assert "test replay_stages ... " in text and "replay_mode " not in text
        for avg in (event["start_load"], event["end_load"]):
            assert len(avg) == 3 and min(avg) >= 0
        rss, = re.findall(r"(\d+)\s+maximum resident set size", text)
        footprint, = re.findall(r"(\d+)\s+peak memory footprint", text)
        cpu, = re.findall(r"([.\d]+) real\s+([.\d]+) user\s+([.\d]+) sys", text)
        assert min(int(rss), int(footprint)) > 0
        processes.append([case, arm, n, event["elapsed_s"], *cpu[1:], rss, footprint,
                          *event["start_load"], *event["end_load"], profile])
        timings = parse(event, "worker", arm)
        if profile == "clean":
            assert not any(k in text for k in ("draw_stage", "predicate_stage", "reader_mode"))
            for phase, timing in zip(PHASES, timings, strict=True):
                capture, _, _, replay, complete, reply = timing[-6:]
                clean.append([case, arm, n, phase, capture, replay, complete, reply])
            continue
        parts = text.split("reader_mode ")[1:]
        for phase, part, timing in zip(PHASES, parts, timings, strict=True):
            assert part.count("predicate_stage ") == part.count("review_timing ") == 1
            row, records = checked_preview(part, timing, [case, arm, n, phase])
            assert counts.setdefault((case, phase), row[-1]) == row[-1]
            (samples if case == MAIN else controls).append(row)
            draws.extend(records)
    summary = []
    for profile, rows, metrics in [(PROFILE, samples, FULL), ("clean", clean, BASIC)]:
        for arm in ARMS:
            for i, metric in enumerate(metrics, len(INDEX)):
                pool = [s[i] for s in rows if s[1] == arm]
                summary.append([profile, arm, metric, len(pool), median(pool), min(pool), max(pool)])
    owner_columns = INDEX + ["owner", "thread"] + [
        side + "_" + metric for side in ["baseline", "candidate"]
        for metric in ["total_us", "setup_us", "luau_us", "read_us", "hits", "misses"]]
    return {
        "samples.csv": table(columns(FULL), samples),
        "controls.csv": table(columns(FULL), controls),
        "clean.csv": table(columns(BASIC), clean),
        "summary.csv": table(["profile", "arm", "metric", "n", "median", "min", "max"], summary),
        "draws.csv": table(owner_columns + ["baseline_fields_us", "candidate_fields_us",
                                            "baseline_tables", "candidate_tables"], draws),
        "processes.csv": table(["case", "arm", "run", "elapsed_s", "user_s", "sys_s",
                                "max_rss_bytes", "footprint_bytes", "start_1m", "start_5m",
                                "start_15m", "end_1m", "end_5m", "end_15m", "profile"], processes),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, default=DIR)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    for name, data in regenerate(*load(args.directory)).items():
        path = args.directory / name
        if args.write:
            with path.open("x") as f:
                f.write(data)
        else:
            assert path.read_text() == data
        print(name, len(data.splitlines()) - 1, "rows verified")
