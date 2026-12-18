"""Single-process paired reads inside a series of independent process launches."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from inject import changes, inputs
from stage import RAW, ROOT

PILOT = ["AB", "BA", "AA", "BB"]
BLOCK = ["AB", "AA", "BA", "BA", "BB", "AB"]
PLANS = (BLOCK + BLOCK[::-1]) * 4


def sha(data):
    return hashlib.sha256(data).hexdigest()


def freeze(work):
    data = inputs()
    for path, text in changes(data).items():
        assert (work / "project" / path).read_text() == text
        data["prepared/" + path] = text
    return data


def trial(work, process, plan, count):
    argv = [work / "reader_pairs", work / "project/fixture", plan, str(count)]
    load = os.getloadavg()
    start = time.monotonic_ns()
    try:
        result = subprocess.run(argv, timeout=4, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        code, out = result.returncode, result.stdout
    except subprocess.TimeoutExpired as error:
        code, out = 124, error.stdout or b""
    elapsed = time.monotonic_ns()-start
    text = out.decode(errors="replace").replace(str(ROOT), "<repo>")
    for path in [work.resolve(), work]:
        text = text.replace(str(path), "<work>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    return dict(process=process, plan=plan, count=count, code=code, output=text,
                elapsed_ns=elapsed, load=load, end_load=os.getloadavg())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--pilot", action="store_true")
    parser.add_argument("--directory", type=Path, default=RAW)
    args = parser.parse_args()
    work = args.work
    if not __debug__ or not (args.pilot or (work / "live.go").exists()):
        raise SystemExit("enable assertions and wait for live.go")
    files = freeze(work)
    header = dict(binary=sha((work / "reader_pairs").read_bytes()),
                  inputs={k: sha(v.encode()) for k, v in files.items()})
    if args.pilot:
        name, plans, count = "pilot", PILOT, 7
    else:
        name, plans, count = "runs", PLANS, 35
        assert header == json.loads((args.directory / "pilot.jsonl").read_text().splitlines()[0])
        with (args.directory / "sources.json.gz").open("xb") as out:
            out.write(gzip.compress(json.dumps(files).encode(), mtime=0))
    with (args.directory / (name + ".jsonl")).open("x") as out:
        print(json.dumps(header), file=out)
        for n, plan in enumerate(plans, 1):
            event = trial(work, n, plan, count)
            print(json.dumps(event), file=out, flush=True)
            print(n, plan, event["code"], event["elapsed_ns"], flush=True)
            assert event["code"] == 0 and event["output"].count(" equal\n") == count
            assert event["output"].endswith(f"verified {plan} {count} release\n")


if __name__ == "__main__":
    main()
