"""Link AppKit release, Luau action, provider computation and tagged result submission."""
import csv
import hashlib
import io
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/drain-async"
window = runpy.run_path(str(HERE.parent / "drain-window/report.py"))
driver, submit = window["driver"], window["submit"]
require, manifest, records = window["require"], window["manifest"], window["records"]
IDS = sorted(range(0, 81920, 5), key=lambda i: -(37 * i % 1009))[:10]


def analyze(row):
    data = window["analyze"](row)
    require(len(row["worker"]) == 2, "expected one provider and one query")
    boot, job = row["worker"]
    ticket = str(boot["pid"])
    require(boot["parent"] == data["pid"] != boot["pid"], "provider parent")
    require(boot["ready"] == dict(ticket=ticket, phase="ready"), "provider identity")
    require(job["request"] == {"from": "shell", "message": dict(ticket=ticket, query="render")},
            "request origin, ticket or query")
    require(job["result"] == dict(ticket=ticket, phase="done", count=16384, ids=IDS), "wrong ranking")
    a, wall, b = boot["anchor"]
    x, epoch, y = row["request"]
    error = abs((wall - (a + b) / 2) - (epoch - (x + y) / 2))
    require(row["start"][0] <= a <= b <= row["callback"][0] and error < 1000, "worker clock")
    origin = row["receipts"][1][8]
    received, start, finish, published = (job[k] - origin for k in ("received", "start", "finish", "published"))
    require(data["up_send_us"] <= received <= start < finish <= published <= data["up_callback_us"],
            "worker order")
    require(job["cpu_ns"] > 0 and finish <= data["up_acquire_us"], "work after result draw")
    require(row["frames"][-1][1:7] == [0, 0, 255, 255, 0, 0], "missing green")
    commits = sorted(t - origin for kind, _, t, _, _ in row["metal"] if kind == "commit" and t >= origin)
    require(data["up_admit_us"] <= commits[0] <= data["up_commit_us"], "pre-admission commit")
    data.update(worker_pid=boot["pid"], worker_error_us=error, up_read_us=received,
                up_start_us=start, up_finish_us=finish, up_publish_us=published,
                compute_us=finish-start, cpu_us=job["cpu_ns"]/1000, send_start_us=start-data["up_send_us"],
                finish_before_admit=int(finish < data["up_admit_us"]),
                up_first_commit_us=commits[0], finish_commit_us=data["up_commit_us"]-finish)
    before = [t for kind, _, t, _, _ in row["metal"] if kind == "commit" and t < origin]
    require(before and row["end"][0] - origin > 500000, "coverage")
    # The drawable just before the color change can itself be a pending frame after release.
    data["prior_age_us"] = origin - max(before)
    data["down_commit"] = int(row["receipts"][0][5] <= max(before) < row["receipts"][1][5])
    admit = next(code for t, kind, code in row["drain"]
                 if kind == "pace" and t - epoch + (x + y) / 2 >= origin and code % 10)
    exact = next(i for i, frame in enumerate(row["frames"]) if frame[1:7] == [0, 0, 255, 255, 0, 0])
    require(all(f[1:7] == row["frames"][-1][1:7] for f in row["frames"][exact:]), "green reverted")
    data.update(admit=admit, before_tick=int(data["up_commit_us"] < data["up_tick_us"]),
                result_first=int(commits[0] == data["up_commit_us"]),
                pending_commits=commits.index(data["up_commit_us"]),
                first_gap_us=commits[0]+data["prior_age_us"],
                commits_500ms=sum(t < 500000 for t in commits),
                up_green_callback_us=row["samples"][exact][7]-origin,
                up_green_display_us=row["frames"][exact][0]-origin)
    down, up = row["samples"][1][-2:]
    require(up - down >= row["dwell"], "hold shorter than requested")
    data.update(posted_hold_us=up-down, post_up_us=origin-row["post"],
                post_start_us=origin-row["post"]+start, post_finish_us=origin-row["post"]+finish,
                post_callback_us=origin-row["post"]+data["up_callback_us"],
                min_following_gap_us=min(b-a for a, b in zip(commits, commits[1:])))
    return data


def verify():
    hashes = manifest(RAW / "guest.sha256")
    pinned = manifest(RAW.parent / "drain-window/guest.sha256")
    for name in ("rune-base-parallel", "rune-candidate-parallel", "Observe.m", "gesture.swift",
                 "Receipt.m", "stamps.swift", "probe.py", "guest.sh"):
        require(hashes[name] == pinned[name], name)
    for name in ("app/main.luau", "app/providers/searcher/provider.toml", "app/providers/searcher/worker.py"):
        source = "provider.toml.txt" if name.endswith(".toml") else Path(name).name
        require(hashlib.sha256((HERE / source).read_bytes()).hexdigest() == hashes[name], name)
    for name, expected in manifest(RAW / "host.sha256").items():
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == expected, name)
    for name in ("main.jsonl", "pilot.jsonl", "guest.txt", "toolbox.sha256"):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == hashes[name], name)
    return hashes


def trials():
    hashes = verify()
    out = []
    previous = 0
    for name, blocks in window["BATCHES"].items():
        submit["frame"]["load_window"](records(RAW / (name + "-load.jsonl")))
        batch = records(RAW / (name + ".jsonl"))
        order = [(i, label) for i in blocks for label in driver["order"](i)]
        require(len(batch) == len(order), "launch count")
        for row, (number, label) in zip(batch, order):
            arm, hold = label.split("-")
            require(row["arm"] == row["host"] == "rune-" + arm + "-parallel", "arm order")
            require(row["mode"] == "trace" and row["sha256"] == hashes[row["host"]], "binary")
            require(row["block"] == number and row["dwell"] == driver["HOLDS"][hold], "hold")
            require(row["delay_ms"] == 250 and "failure" not in row and previous < row["start"][0], "launch")
            previous = row["end"][2]
            trial = analyze(dict(row, condition=label))
            if number >= 0:
                out.append(trial)
    return out


TIMES = ("up_send_us", "up_read_us", "up_start_us", "up_finish_us", "up_publish_us",
         "up_admit_us", "up_first_commit_us", "up_commit_us", "up_callback_us", "up_display_us",
         "up_green_callback_us", "send_start_us", "compute_us", "cpu_us", "finish_commit_us",
         "first_gap_us", "gap_us", "commits_500ms", "post_up_us", "post_start_us", "post_finish_us",
         "post_callback_us", "min_following_gap_us")


def groups():
    data = trials()
    result = {}
    for key in driver["CELLS"]:
        sample = [r for r in data if r["condition"] == key]
        result[key] = dict(n=len(sample), waits=sum(r["wait"] for r in sample),
                           early=sum(r["early"] for r in sample),
                           finish_before_admit=sum(r["finish_before_admit"] for r in sample),
                           before_tick=sum(r["before_tick"] for r in sample),
                           result_first=sum(r["result_first"] for r in sample),
                           **{column: median(r[column] for r in sample) for column in TIMES})
    return result


def pairs():
    index = {(r["block"], r["condition"]): r for r in trials()}
    result = {}
    for hold in driver["HOLDS"]:
        all_pairs = [(index[i, "base-" + hold], index[i, "candidate-" + hold])
                     for i in window["BATCHES"]["main"]]
        result[hold] = {}
        for name, selected in (("all", all_pairs),
                               ("both_wait", [(a, b) for a, b in all_pairs if a["wait"] and b["wait"]])):
            values = dict(n=len(selected))
            if selected:
                for column in TIMES:
                    deltas = [b[column] - a[column] for a, b in selected]
                    values[column] = median(deltas)
                    values[column + "_lower"] = sum(d < 0 for d in deltas)
            result[hold][name] = values
    return result


def csv_text():
    rows = trials()
    buf = io.StringIO()
    writer = csv.DictWriter(buf, fieldnames=list(rows[0]), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return buf.getvalue()


if __name__ == "__main__":
    if sys.argv[1:] == ["--csv"]:
        sys.stdout.write(csv_text())
    else:
        print(json.dumps(dict(groups=groups(), pairs=pairs()), indent=2))
