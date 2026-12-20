"""Join Rune draw brackets with the actual Metal commit on the same monotonic clock."""
import csv
from hashlib import sha256
import io
import json
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/rune-wakes"
timeline = runpy.run_path(str(HERE.parent/"reader-submit/timeline.py"))["timeline"]
BATCHES = dict(pilot=[0], first=[1,2,3,4], second=[5,6,7,8],
               check=[0], left=[1,2,3,4], right=[5,6,7,8])


def require(ok, what):
    if not ok:
        raise ValueError(what)


def read(batch):
    path = RAW / (batch+".jsonl")
    log = ("pair-" if batch in ("check","left","right") else "") + batch + ".log"
    require(sha256(path.read_bytes()).hexdigest() in (RAW/log).read_text(), "transfer digest")
    return [json.loads(line) for line in path.read_text().splitlines()]


def analyze(r):
    require(r["host"] == "rune" and r["tagged"], "host")
    timeline(r)
    launch = r["launch"]
    speed = int(launch in (1,2,7,8))
    arm = {None:"trace", 0:"control", 1:"candidate"}[r.get("opt")]
    label = dict(launch=launch, speed=speed, arm=arm)
    require(r["style"] == ("b151d4c702bb2d166f9c9a6f0ce1ccb52692362ee8b03460d03c7a02cda83b55",
                           "e0af7903d796dc01bcdd9f533562fffcc03cfcff80bb22c0e7fbd05745e26900")[speed], "style")
    require(r["speed"] == speed and r["first"] == "BAABABBA"[(launch-1)%8], "schedule")
    num,den = r["ready"][:2]
    probe = r["probe"]
    require(len(probe) == r["probe_lines"], "missing probe")
    # The inherited substring counter includes our own 'mf_wake ... submit [0]' lines.
    require(r["metal_lines"] == len(r["metal"]) + sum(k=="submit" for _,k,_ in probe), "metal records")
    commits = [(n,t*num//den) for k,n,t,a,b in r["metal"] if k == "commit"]
    require(len(set(n for n,t in commits)) == len(commits), "drawable sequence")
    witness = r["clicks"][-1][0][6]*num/den
    stop = r["stop_us"]*1000
    require(stop-witness >= 1_200_000_000, "quiet interval")
    rows = []
    start = 0
    for i, (stamp,key,settle) in enumerate(probe):
        if key != "settle":
            continue
        group = probe[start:i]
        start = i+1
        def entries(kind):
            return [(t,v) for t,k,v in group if k == kind]
        index = len(rows)
        require(index < len(commits), "missing commit")
        drawable, at = commits[index]
        require(index == 0 or commits[index-1][1] < at, "commit order")
        require(all(len(entries(k)) == 1 for k in ("image","submit","returned")), "bracket count")
        submit = entries("submit")[0][0]
        returned = entries("returned")[0][0]
        require(submit <= at <= returned <= stamp, "commit outside bracket")
        same,quiet,animating,count = entries("image")[0][1]
        idle,moving,stale,live,window,timer = settle
        require(idle == int(not any(settle[1:])), "settle flags")
        draw = max(j for j,(_,k,_) in enumerate(group) if k=="draw")
        prior = group[draw-1][1:] if draw else []
        trigger = "tick" if prior == ["wake",[2]] else "redraw" if prior == ["event",[1]] else "other"
        reasons = [v[0] for t,v in entries("commit")]
        ends = entries("step_end")
        rows.append(dict(**label, drawable=drawable, commit_us=at/1000, trigger=trigger,
                         why="+".join(map(str,reasons)) or "-", anim=ends[-1][1][1] if ends else None,
                         queue=ends[-1][1][2] if ends else None, stale=stale, timer=timer, same=same,
                         idle=idle, tail=int(witness < at < stop), from_witness_us=round((at-witness)/1000,3),
                         app_wakes=sum(v==[1] for t,v in entries("wake")),
                         app_redraws=sum(v[0] and v[3] for t,v in entries("drain")),
                         press=sum(v[0] for t,v in entries("on_press")), moving=moving, quiet=quiet,
                         instances=count, submit_ns=submit, returned_ns=returned))

    require(len(rows) == len(commits), "unmatched submissions")
    presses = [e for e in rows if e["press"]]
    require(len(presses)==27 and all(e["press"]==1 for e in presses), "press coverage")
    rules = r.get("rules", [])
    if arm != "trace":
        require(sum(rule[2] for rule in rules)==27 and all(s==r["opt"]*eligible and
                (not eligible or (prior and not during)) for prior,during,eligible,s in rules), "policy")
    tail = [e for e in rows if e["tail"]]
    intervals = [(r["clicks"][i-1][0][6]*num/den, r["clicks"][i][0][2]*num/den) for i in range(3,27)]
    windows = sum(lo < t < hi for lo,hi in intervals for n,t in commits)
    return dict(**label, clicks=len(presses), final=len(tail),
                after500=sum(e["from_witness_us"]>500000 for e in tail),
                same=sum(e["same"] for e in tail), between=windows, commits=len(rows),
                skips=sum(rule[3] for rule in rules), retained=sum(not rule[3] for rule in rules),
                last_us=tail[-1]["from_witness_us"] if tail else None, quiet_us=int((stop-witness)/1000)), rows


def replay():
    require(__debug__, "run without -O")
    def manifest(path):
        return dict(line.split("  ")[::-1] for line in path.read_text().splitlines())
    original = manifest(RAW.parent/"reader-instant/payload.sha256")
    for which, build in (("payload", "trace"), ("pair", "candidate")):
        data = manifest(RAW/(which+".sha256"))
        require(data.keys() == original.keys(), "payload names")
        require(all(data[k] == original[k] for k in data if k not in ("run.py","rune")), "fixture")
        require(data["rune"] in (RAW/(build+".log")).read_text().splitlines()[-1], "binary digest")
    windows, submissions = [], []
    for batch, launches in BATCHES.items():
        records = read(batch)
        paired = batch in ("check","left","right")
        expected = [(i,opt) for i in launches for opt in
                    (([0,1] if i%2 else [1,0]) if paired else [None])]
        require([(r["launch"],r.get("opt")) for r in records] == expected, "order")
        for record in records:
            trial, rows = analyze(record)
            if record["launch"]:
                windows.append(trial)
                submissions.extend(rows)
    return windows, submissions


def trials():
    return replay()[0]


def submissions():
    return replay()[1]


def groups():
    data = trials()
    result = {}
    for arm in ("trace","control","candidate"):
        for speed in (0,1):
            sample = [r for r in data if (r["arm"], r["speed"]) == (arm,speed)]
            keys = ("clicks","final","after500","same","between","commits","skips","retained")
            result[f"{arm}-{speed}"] = dict(n=len(sample), **{k:sum(r[k] for r in sample) for k in keys})
    return result


def csv_text(rows):
    output = io.StringIO()
    writer = csv.DictWriter(output, fieldnames=list(rows[0]), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return output.getvalue()


if __name__ == "__main__":
    if sys.argv[1:] == ["--csv"]:
        sys.stdout.write(csv_text(trials()))
    elif sys.argv[1:] == ["--submissions"]:
        sys.stdout.write(csv_text(submissions()))
    else:
        print(json.dumps(groups(), indent=2))

