"""Record the real serial controller in a new directory, after timing handoff."""
import argparse
import gzip
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from prepare import DIR, FILES, FIELDS, HERE, PATCH, ROOT, TEST, diff, probes, version
from collect import MAIN, SHARED, ENTRY, sha, measure

ARMS = ("baseline", "candidate")
ABBA = [*ARMS, *reversed(ARMS)]
BAAB = [*reversed(ARMS), *ARMS]
BINARIES = [prefix + arm for prefix in ["", "clean-"] for arm in ARMS]


def sequence():
    for case, profile, order in [(MAIN, "profile", ABBA + BAAB),
                                 (MAIN, "clean", (BAAB + ABBA) * 2),
                                 ("dense-8-4", "profile", ABBA),
                                 ("dense-96-1", "profile", ABBA)]:
        for n, arm in enumerate(order, 1):
            yield case, n, arm, profile


def sources(work):
    data = {}
    for key in [*SHARED, TEST, *FILES]:
        path = work / "checks" / key
        text = path.read_text()
        if key not in (FIELDS, TEST):
            assert text == (ROOT / key).read_text()
        if key != FIELDS:
            data[key] = text
    if (DIR / "sources.json.gz").exists():
        base = version(DIR, "sources.json.gz")["baseline/" + FIELDS]
    else:
        base = (work / "before.rs").read_text()
    after = (work / "checks" / FIELDS).read_text()
    data["candidate.patch"] = PATCH.read_text()
    assert diff(base, after) == data["candidate.patch"]
    for arm, body in zip(ARMS, (base, after), strict=True):
        data[arm + "/" + FIELDS] = body
        files = {k: body if k == FIELDS else data[k] for k in FILES}
        for k, text in probes(files, arm).items():
            data[arm + "/probe/" + k] = text
    return data


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--directory", type=Path, default=DIR)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    work = args.work
    if not __debug__ or not (args.check or (work / "live.go").exists()):
        raise SystemExit("enable assertions and wait for live.go")
    files = sources(work)
    header = dict(test=ENTRY, binaries={k: sha((work / k).read_bytes()) for k in BINARIES},
                  inputs={k: sha(v.encode()) for k, v in files.items()})
    if args.check:
        print(header["binaries"], len(files), "inputs")
        return
    with (args.directory / "sources.json.gz").open("xb") as f:
        f.write(gzip.compress(json.dumps(files).encode(), mtime=0))
    with (args.directory / "runs.jsonl").open("x") as out:
        print(json.dumps(header), file=out, flush=True)
        for case, n, arm, profile in sequence():
            binary = arm if profile == "profile" else "clean-" + arm
            event = measure(work / binary, case, n, arm)
            event.update(profile=profile, binary=header["binaries"][binary])
            print(json.dumps(event), file=out, flush=True)
            print(case, arm, profile, n, event["code"], event["elapsed_s"], flush=True)
            if event["code"]:
                raise SystemExit("worker journey failed")


if __name__ == "__main__":
    main()
