"""Reconstruct every study table offline or validate a fresh paired run."""
import argparse
from collections import Counter
import csv
import gzip
import io
import json
from pathlib import Path
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from prepare import HERE, RAW, generate, sha, load_manifest
from run import schedule
from receipts import BUFFERS, PAIRS, SAMPLES, SUMMARY, buffers, checked, detached, link, matched


def table(columns, data):
    out = io.StringIO()
    writer = csv.writer(out,lineterminator="\n")
    writer.writerow(columns.split())
    for row in data:
        assert len(row) == len(columns.split())
        writer.writerow(row)
    return out.getvalue()


def historical(directory):
    # Previous experiment encoded an acquisition in the pixels, not a state.
    # Keep this independent check separate from this study's texture joins.
    from hashlib import sha256
    data = gzip.decompress((directory/"historical.jsonl.gz").read_bytes())
    assert sha256(data).hexdigest() == "e700be973d640c96c6c872cbd381a23a4656da87c4f0bffb60d9b577e6be9b6d"
    result = []
    for row in map(json.loads,data.splitlines()):
        num,den = row["ready"][:2]
        readings = checked(row["all"],row["first"],num,den,1397)
        assert row["metal_lines"] == len(row["metal"])
        events = {(kind,n):(tick,a,b) for kind,n,tick,a,b in row["metal"]}
        assert len(events) == row["metal_lines"] and row["complete"]
        prior = 0
        for view,tag,click in zip(readings[1:],row["tags"][1:],row["clicks"],strict=True):
            index,arm,selected,_,end = view
            word = tag[0]
            seq = (word >> 12)&4095
            assert word>>24 == 211 and seq > prior and word&4095 == 4095-seq
            prior = seq
            at,ident,fmt = events["acquire",seq]
            commit,entry,returned = events["commit",seq]
            complete,status,size = events["complete",seq]
            _,sid,presented = events["shown",seq]
            assert (sid,fmt,status,size,presented) == (ident,80,4,12288,0)
            assert at <= entry <= commit <= returned and commit <= complete
            receipt,logs = click
            assert logs == [row["all"][index+1]] and receipt[5] == selected
            assert end <= commit*num//den and commit <= receipt[6]
            result.append([row["host"],row["launch"],index,arm,selected,seq,ident,presented])
    assert len(result) == 216
    return result


def validate_sources(directory):
    inputs = load_manifest(directory/"payload.sha256")
    base = load_manifest(directory/"base.sha256")
    assert set(inputs) == set(base)-{"marker.swift","Submit.m"} | {
        "app/providers/pulse/provider.toml","app/providers/pulse/pulse.py","Probe.m","build.sh"}
    for name,digest in inputs.items():
        if name in ("gpui","rune","session.swift") or name.startswith("app/components/") or name in (
                "app/style.luau","app/main.luau"):
            assert digest == base[name]
        elif name == "Probe.m":
            assert (directory/name).read_text() == generate((directory/"Base.m").read_text(),
                                                           (HERE/"Read.m").read_text())
            assert sha(directory/name) == digest
        else:
            path = HERE/("inbox.luau" if name=="app/mods/inbox/main.luau" else Path(name).name)
            assert sha(path)==digest
    initial = load_manifest(directory/"initial.sha256")
    initial_provider = initial.pop("app/providers/pulse/provider.toml")
    assert initial_provider == sha(directory/"provider-initial.txt")
    inputs.pop("app/providers/pulse/provider.toml")
    first = load_manifest(directory/"first-payload.sha256")
    first.pop("app/providers/pulse/provider.toml")
    assert first == initial and first.pop("run.py")==sha(directory/"first-run.py")
    inputs.pop("run.py")
    assert first == inputs
    if (directory/"provider.log").exists():
        for line,expected in zip((directory/"provider.log").read_text().splitlines(), (1,11), strict=True):
            row = json.loads(line)
            assert row["eof"] and row["limit"] == expected
            assert [step for step,t in row["received"]] == list(range(1,expected+1))
            assert all(a[1]<b[1] for a,b in zip(row["received"],row["received"][1:]))
    if (directory/"prior.sha256").exists():
        prior = load_manifest(directory/"prior.sha256")
        assert sha(directory/"Base.m")==prior["reader-hardware/Probe.m"]
        assert sha(directory/"base.sha256")==prior["raw/reader-submit/payload.sha256"]
        assert sha(directory/"historical.jsonl.gz")==prior["raw/reader-hardware/reader-submit-first.jsonl.gz"]


def series(directory,batch):
    trials = list(map(json.loads,(directory/(batch+".jsonl")).read_text().splitlines()))
    assert [(r["host"],r["first"],r["launch"]) for r in trials]==list(schedule(batch))
    assert len({r["pid"] for r in trials})==len(trials)
    assert len({r["model"] for r in trials})==1
    return trials


def analyze(directory,batches):
    samples, buffers = [], []
    models = set()
    for batch in batches:
        for record in series(directory,batch):
            models.add(record["model"])
            draws, frames = link(batch,record)
            samples.extend(draws)
            buffers.extend(frames)
    assert len(models)==1
    tables = {"samples.csv":table(SAMPLES,samples),"buffers.csv":table(BUFFERS,buffers)}
    if "paired" in batches:
        pairs,summary = matched(samples)
        tables.update({"pairs.csv":table(PAIRS,pairs),"summary.csv":table(SUMMARY,summary)})
    return tables


def regenerate(directory):
    validate_sources(directory)
    tables = {"detached.csv":table(BUFFERS,detached(directory/"detached.trace")),
              "historical.csv":table("host launch draw arm selected seq drawable presented_us",
                                     historical(directory))}
    if (directory/"first-pilot.jsonl").exists():
        source = directory/"first-pilot.jsonl"
        assert sha(source) in (directory/"first-guest-pilot.log").read_text()
        assert (directory/"restage.log").read_text().split()[0] in (directory/"first-guest-deploy.log").read_text()
        failed, prefix = [], []
        for event in map(json.loads,source.read_text().splitlines()):
            prefix.extend(link("first-pilot",event)[0])
            n,d,frames = buffers(event["events"],True)
            origin = event["events"][0][2]
            steps = sorted({r[2] for r in frames if r[2] is not None})
            assert steps == list(range(12 if event["host"]=="gpui" else 11))
            views = event["views"][1:]
            assert [r[2] for r in views] == steps and all(r[5]==1+r[2]%2 for r in views)
            failed.append([event["host"],len(views),len(steps),len(frames),
                           (views[-1][8]*n//d-origin)/1000,(event["events"][-1][2]-origin)/1000])
        tables["initial-states.csv"] = table(SAMPLES,prefix)
        tables["first-pilot.csv"]=table("host dense_views states acquired last_view_us last_event_us",failed)
    if (directory/"paired.jsonl").exists():
        for batch in ("pilot","paired"):
            assert sha(directory/f"{batch}.jsonl") in (directory/f"guest-{batch}.log").read_text()
        deploy = (directory/"guest-deploy.log").read_text()
        finish = (directory/"guest-finish.log").read_text()
        for name in load_manifest(directory/"payload.sha256"):
            assert name+": OK" in deploy and name+": OK" in finish
        assert all(x in finish for x in ("restored","suspended","released","Probe.dylib: OK"))
        assert (directory/"retry-stage.log").read_text().split()[0] in deploy
        tables.update(analyze(directory,["pilot","paired"]))
    return tables


def describe(tables):
    if "samples.csv" not in tables:
        return
    for host in ("gpui","rune"):
        rows = [row for row in csv.DictReader(io.StringIO(tables["samples.csv"])) if row["host"]==host]
        warm = [r for r in rows if r["batch"]=="paired" and int(r["draw"])>=4]
        print(host,"all",len(rows),Counter(r["status"] for r in rows))
        if warm:
            print(host,"warm",len(warm),"copies",sum(int(r["copies"]) for r in warm))
            frames = [r for r in csv.DictReader(io.StringIO(tables["buffers.csv"]))
                      if r["host"]==host and r["batch"]=="paired"]
            print(host,len(frames),"acquired",Counter(r["status"] for r in frames))
            print(host,"identified",sum(bool(r["draw"]) for r in frames))
            for key in ("read_commit_us","view_commit_us","view_present_us"):
                values = [float(r[key]) for r in warm if r[key]]
                if values:
                    print(key,len(values),median(values),min(values),max(values))
    if "summary.csv" in tables:
        print(tables["summary.csv"])


def manifest(directory):
    for file,digest in load_manifest(directory/"scripts.sha256").items():
        assert sha(HERE/file)==digest, file
    expected = load_manifest(directory/"SHA256SUMS")
    assert set(expected) == {f.name for f in directory.iterdir() if f.name != "SHA256SUMS"}
    for name,value in expected.items():
        assert sha(directory/name)==value, name


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    parser = argparse.ArgumentParser()
    parser.add_argument("--capture",type=Path,help="new directory containing run.py JSONL")
    parser.add_argument("--pilot-only",action="store_true")
    parser.add_argument("--write",action="store_true")
    args = parser.parse_args()
    directory = args.capture or RAW
    if args.capture:
        tables = analyze(directory,["pilot"] if args.pilot_only else ["pilot","paired"])
    else:
        if not args.write:
            manifest(directory)
        tables = regenerate(directory)
    for name,text in tables.items():
        if args.write:
            with (directory/name).open("x") as out:
                out.write(text)
        elif not args.capture:
            assert (directory/name).read_bytes()==text.encode(), name
        print(name,len(text.splitlines())-1)
    describe(tables)
