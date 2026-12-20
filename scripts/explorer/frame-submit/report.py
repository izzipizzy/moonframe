"""Replay drawable-tagged clicks. All campaign times and signed deltas are in µs."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/frame-submit"
frame = runpy.run_path(str(HERE.parent / "frame-delivery/report.py"))
order, require, manifest = frame["order"], frame["require"], frame["manifest"]
CELLS = ("rune-tag", "gpui-tag", "rune-control", "gpui-control")
PAIRS = (("rune-tag", "gpui-tag"), ("rune-control", "gpui-control"),
         ("rune-tag", "rune-control"), ("gpui-tag", "gpui-control"))
GUARD = b"                    guard x >= 0, x + 23 * step < width else { continue }\n"


def records(name):
    return [json.loads(line) for line in (RAW / (name + ".jsonl")).read_text().splitlines()]


def measured_digest(content):
    # The VM observer predated a single defensive bounds check on the fixed 1280-wide input.
    require(content.count(GUARD) == 1, "observer bounds guard")
    return hashlib.sha256(content.replace(GUARD, b"")).hexdigest()


def verify():
    hashes = manifest(RAW / "guest.sha256")
    hashes.update(manifest(RAW / "linger.sha256"))
    for file, sha in manifest(RAW.parent / "frame-delivery/guest.sha256").items():
        if file != "pixel" and not file.endswith(".jsonl"):
            require(hashes[file] == sha, file)
    for file in ("Submit.m", "linger.py", "pilot.jsonl", "paired.jsonl", "linger.jsonl"):
        path = (HERE if file.endswith((".m", ".py")) else RAW) / file
        require(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[file], file)
    host = manifest(RAW / "host.sha256")
    for file in ("../../frame-delivery/load.py", "../../frame-submit/submit.py",
                 "pilot-load.jsonl", "paired-load.jsonl", "linger-load.jsonl"):
        require(hashlib.sha256((RAW / file).read_bytes()).hexdigest() == host[file], file)
    require(measured_digest((HERE / "submit.py").read_bytes()) == hashes["submit.py"], "measured driver")
    return hashes


def decode(tag):
    bits, x, y, step = tag
    if not bits:
        require(x == y == step == 0, "invalid missing tag")
        return 0
    number = (bits >> 8) & 255
    require(bits >> 16 == 0xd3 and number and (bits & 255) == 255 - number, "invalid code")
    center = 640 + 16 * step + step // 2
    require(step in (4, 8) and x in (center, center - 1) and x + 23 * step < 1280
            and 180 <= y < 540 and y % 2 == 0,
            "invalid tag location")
    return number


def drawables(row):
    events = {}
    for kind, number, at, a, b in row["metal"]:
        item = events.setdefault(number, {})
        require(kind in ("acquire", "request", "commit", "direct", "complete", "shown")
                and kind not in item, "duplicate or unknown event")
        item[kind] = (at, a, b)
    require(sorted(events) == list(range(1, len(events) + 1)), "acquisition sequence")
    for number, item in events.items():
        require({"acquire", "commit", "direct", "complete"} <= item.keys(), "incomplete drawable")
        acquired, identifier, fmt = item["acquire"]
        commit, entry, returned = item["commit"]
        complete, status, size = item["complete"]
        require(1 <= number <= 255 and fmt == 80 and status == 4 and size == 192 * 16 * 4,
                "missing BGRA8 stripe or incomplete command buffer")
        require(acquired <= entry <= commit <= returned and commit <= complete, "commit chronology")
        require(commit <= item["direct"][0], "present call before commit")
        if "request" in item:
            require(acquired <= item["request"][0] <= entry, "request chronology")
        if "shown" in item:
            require(item["shown"][1] == identifier, "drawable ID mismatch")
    return events


def match(row):
    require(len(row["tags"]) == len(row["frames"]), "unpaired tags")
    numbers = [decode(tag) for tag in row["tags"]]
    if not row["stripe"]:
        require(not any(numbers) and not row["metal"], "unexpected control tag")
        return None
    items = drawables(row)
    previous = 0
    for i, number in enumerate(numbers):
        if not number and i == 0:
            continue  # Initial reference can precede a readable stripe.
        require(number in items and number >= previous, "unknown or reversed tag")
        require(items[number]["direct"][0] <= row["samples"][i][7], "buffer before present call")
        previous = number
    index = next(i for i, f in enumerate(row["frames"]) if i and f[7])
    number = numbers[index]
    require(0 < numbers[index - 1] < number and "request" in items[number], "first change tag")
    return index, number, items[number]


def intervals(row):
    result = frame["intervals"](row)
    linked = match(row)
    if linked is None:
        return result
    index, _, item = linked
    post = row["post"]
    commit, entry, returned = item["commit"]
    callback = row["samples"][index][7]
    require(post <= item["request"][0] <= commit <= callback, "unrelated commit")
    require(post + result["dispatch"] <= commit, "tagged submit before shell")
    result.update(acquire=item["acquire"][0] - post, request=item["request"][0] - post,
                  commit=commit - post, present_call=item["direct"][0] - post,
                  complete=item["complete"][0] - post, tag_cost=commit - entry,
                  commit_cost=returned - commit, dispatch_to_commit=commit - post - result["dispatch"],
                  commit_to_display=row["frames"][index][0] - commit,
                  commit_to_callback=callback - commit)
    return result


def validate(rows, blocks, hashes):
    expected = [(i, h, stripe) for i in blocks for h, stripe in order(-1 if i == -2 else i)]
    require(len(rows) == len(expected), "trial count")
    require(len({row["pid"] for row in rows}) == len(rows), "PID reuse")
    data = {}
    previous = 0
    for row, (block, host, stripe) in zip(rows, expected):
        require(row["host"] == row["arm"] == host and row["sha256"] == hashes[host], "binary")
        require(row["block"] == block and row["stripe"] is stripe and row["hook"] is True
                and row["delay_ms"] == 0, "condition order")
        require(previous < row["start"][0] and "failure" not in row, "overlap or failure")
        if block == -2:
            require(row["linger_end"][0] - row["end"][2] >= 2000000, "short hold")
        previous = row.get("linger_end", row["end"])[2]
        label = host.split("-")[0] + ("-tag" if stripe else "-control")
        data.setdefault(label, {})[block] = intervals(row)
    return data


def groups():
    hashes = verify()
    for name in ("pilot", "paired", "linger"):
        frame["load_window"](records(name + "-load"))
    validate(records("pilot"), [-1], hashes)
    validate(records("linger"), [-2], hashes)
    data = validate(records("paired"), range(6), hashes)
    yield from data.items()
    for left, right in PAIRS:
        yield left + "-minus-" + right, {
            i: {k: v - data[right][i][k] for k, v in metrics.items() if k in data[right][i]}
            for i, metrics in data[left].items()
        }


def campaign():
    for label, samples in groups():
        for metric in samples[0]:
            values = [row[metric] for row in samples.values()]
            yield [label, metric, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def links():
    data = dict(groups())
    keys = list(data["rune-tag"][0])
    yield ["block", "condition", "pid", "callback_id", "display_us", "previous_tag",
           "tag", "drawable_id", "handler_us", "presented_us", "rune_submit_after_commit_us", *keys]
    for row in records("paired"):
        label = row["arm"].split("-")[0] + ("-tag" if row["stripe"] else "-control")
        timing = data[label][row["block"]]
        index = next(i for i, f in enumerate(row["frames"]) if i and f[7])
        linked = match(row)
        values = [None] * 5
        submit_offset = None
        if linked:
            _, number, item = linked
            at, _, presented = item.get("shown", (None, None, None))
            values = [decode(row["tags"][index - 1]), number, item["acquire"][1], at, presented]
            if label == "rune-tag":
                # A chronological cross-check. Only the stripe identifies the drawable.
                a, epoch, b = row["request"]
                offset = epoch - (a + b) / 2
                settled = next(t for t, k, h in row["marks"] if (k, h) == ("settled", "shell"))
                submitted = next(t for t, k, h in row["marks"]
                                 if (k, h) == ("submitted", "rune") and t >= settled)
                submit_offset = submitted - offset - item["commit"][0]
        yield [row["block"], label, row["pid"], row["samples"][index][0], row["frames"][index][0],
               *values, submit_offset, *(timing.get(k) for k in keys)]


def coverage():
    """Count decoded samples separately from command submissions and presentation callbacks."""
    hashes = verify()
    result = {}
    for name, blocks in (("pilot", [-1]), ("paired", range(6)), ("linger", [-2])):
        rows = records(name)
        validate(rows, blocks, hashes)
        probes = [r for r in rows if r["stripe"]]
        tags = [decode(tag) for row in probes for tag in row["tags"]]
        calls = [e for row in probes for e in row["metal"] if e[0] == "shown"]
        changes = [match(r)[2] for r in probes]
        result[name] = dict(
            linked_changes=len(changes),
            tagged_samples=len(tags),
            decoded=sum(n > 0 for n in tags),
            acquired=sum(len(drawables(r)) for r in probes),
            seen_drawables=sum(len({decode(tag) for tag in r["tags"]} - {0}) for r in probes),
            control_samples=sum(len(r["tags"]) for r in rows if not r["stripe"]),
            presented_handlers=len(calls),
            changed_handlers=sum("shown" in item for item in changes),
            positive_presented_times=sum(e[-1] > 0 for e in calls),
        )
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--links", action="store_true")
    mode.add_argument("--load", action="store_true")
    mode.add_argument("--coverage", action="store_true")
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    if args.load:
        verify()
        print(json.dumps(frame["load_window"](records("paired-load")), indent=2))
    elif args.coverage:
        print(json.dumps(coverage(), indent=2))
    elif args.links:
        writer.writerows(links())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign())
