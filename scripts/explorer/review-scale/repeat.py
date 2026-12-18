"""Alternate the exact historical and current debug binaries for one large case."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time

from record import ROOT, sha, test_name
from verify import DIR, parse, reports, runs


CASE = "dense-96-4"
ORDER = [("baseline", 1), ("optimized", 1), ("optimized", 2), ("baseline", 2)]
HOSTS = ("rune", "gpui")


def identities(directory):
    identities = {}
    for host in HOSTS:
        for arm in ("baseline", "optimized"):
            runs(directory, arm, host)
            name = f"{arm}-{host}"
            with (directory / f"{name}.jsonl").open() as file:
                identities[name] = json.loads(file.readline())
    return identities


def measure(binary, host, arm, index):
    start = time.monotonic()
    try:
        result = subprocess.run([binary, "--exact", test_name(host), "--ignored",
                                 "--nocapture", "--test-threads=1"], cwd=ROOT,
                                env=dict(os.environ, MF_REVIEW_SCALE=CASE), timeout=45,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        code, output = result.returncode, result.stdout
    except subprocess.TimeoutExpired as exc:
        code, output = 124, exc.stdout or b""
    text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    return dict(renderer=host, arm=arm, case=CASE, run=index, code=code,
                elapsed_s=time.monotonic() - start, output=text)


def verify(directory, write=False):
    header, *events = (json.loads(s) for s in (directory / "repeat/runs.jsonl").read_text().splitlines())
    assert header == identities(directory)
    samples = []
    sequence = [(host, arm, n) for host in HOSTS for arm, n in ORDER]
    for event, key in zip(events, sequence, strict=True):
        assert (event["renderer"], event["arm"], event["run"]) == key
        assert event["case"] == CASE
        samples.extend(parse(event, key[0], key[1]))
    for name, data in reports(samples).items():
        path = directory / "repeat" / name
        if write:
            with path.open("x") as out:
                out.write(data)
        else:
            assert path.read_text() == data
    print("Verified", len(samples), "repeat previews")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries", type=Path, help="record fresh results using this directory")
    parser.add_argument("--directory", default=DIR, type=Path)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    directory = args.directory
    if args.binaries:
        header = identities(directory)
        for name, info in header.items():
            assert sha((args.binaries / name).read_bytes()) == info["binary"]
        (directory / "repeat").mkdir(exist_ok=True)
        with (directory / "repeat/runs.jsonl").open("x") as out:
            print(json.dumps(header), file=out, flush=True)
            for host in HOSTS:
                for arm, index in ORDER:
                    binary = args.binaries.resolve() / f"{arm}-{host}"
                    row = measure(binary, host, arm, index)
                    print(json.dumps(row), file=out, flush=True)
                    print(host, arm, index, row["code"], row["elapsed_s"], flush=True)
                    if row["code"]:
                        raise SystemExit("repeat failed")
    verify(directory, write=bool(args.binaries))


if __name__ == "__main__":
    main()
