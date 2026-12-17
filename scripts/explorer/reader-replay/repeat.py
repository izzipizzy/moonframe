"""Fixed 24 adjacent pairs with no table clocks. Keep the initial study intact."""
import argparse
import json
from pathlib import Path
import sys
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parent))
from serial import ABBA, BAAB, ARMS, DIR, MAIN, measure, sha
from verify_reader import BASIC, PHASES, columns, load, parse, table, verify_inputs

ORDER = (ABBA + BAAB) * 6


def collect(work, directory, header):
    if not (work / "live2.go").exists():
        raise SystemExit("wait for second measurement slot")
    for arm in ARMS:
        key = "clean-" + arm
        assert sha((work / key).read_bytes()) == header["binaries"][key]
    with (directory / "repeat.jsonl").open("x") as f:
        for n, arm in enumerate(ORDER, 1):
            key = "clean-" + arm
            event = measure(work / key, MAIN, n, arm)
            event.update(profile="clean", binary=header["binaries"][key])
            print(json.dumps(event), file=f, flush=True)
            print(n, arm, event["code"], event["elapsed_s"], flush=True)
            if event["code"]:
                raise SystemExit("repeat failed")


def report(header, events):
    samples, launches, load_avg = [], [], []
    for n, (arm, event) in enumerate(zip(ORDER, events, strict=True), 1):
        assert (event["case"], event["arm"], event["run"], event["profile"]) == (MAIN, arm, n, "clean")
        assert event["binary"] == header["binaries"]["clean-" + arm]
        assert event["elapsed_s"] > 0
        assert "test replay_stages ... " in event["output"]
        assert not any(k in event["output"] for k in ("draw_stage", "predicate_stage", "reader_mode"))
        for avg in (event["start_load"], event["end_load"]):
            assert len(avg) == 3 and min(avg) >= 0
            load_avg.append(avg[0])
        rows = parse(event, "worker", arm)
        for phase, timing in zip(PHASES, rows, strict=True):
            capture, _, _, replay, complete, reply = timing[-6:]
            samples.append([MAIN, arm, n, phase, capture, replay, complete, reply])
        launches.append((arm, median(t[-3] for t in rows)))
    pairs = []
    for i in range(0, len(launches), 2):
        by_arm = dict(launches[i:i+2])
        a, b = (by_arm[arm] for arm in ARMS)
        pairs.append([i//2+1, ORDER[i], a, b, 100*(1-b/a)])
    for metric, index in (("replay", -3), ("reply", -1)):
        print(metric, "us", [median(s[index] for s in samples if s[1] == arm) for arm in ARMS])
        for phase in PHASES:
            print(phase, [median(s[index] for s in samples if s[1] == arm and s[3] == phase) for arm in ARMS])
    print("1min load", min(load_avg), max(load_avg))
    gains = [p[-1] for p in pairs]
    wins = sum(g > 0 for g in gains)
    print("wins", wins, "/", len(pairs), "median reduction %", median(gains))
    print("screen passed", wins >= 18 and median(gains) >= 3)
    return {"repeat.csv": table(columns(BASIC), samples),
            "pairs.csv": table(["pair", "first", "baseline_us", "candidate_us", "reduction_pct"], pairs)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, default=DIR)
    parser.add_argument("--collect", type=Path)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    header, _, inputs = load(args.directory)
    verify_inputs(header, inputs)
    if args.collect:
        collect(args.collect, args.directory, header)
    events = [json.loads(r) for r in (args.directory / "repeat.jsonl").read_text().splitlines()]
    for name, text in report(header, events).items():
        path = args.directory / name
        if args.write:
            with path.open("x") as f:
                f.write(text)
        else:
            assert path.read_text() == text
