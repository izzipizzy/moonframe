"""Measure intervening drawable commits, including the quiet tail of each launch."""
import csv
import gzip
from io import StringIO
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from stage import HERE, RAW, SUBMIT, manifest, sha
sys.path.insert(0, str(HERE / "reader-submit"))
from metal import commands, link, target_ns
from report import records

BATCHES = ("pilot", "first", "second")
FIELDS = ("host", "launch", "speed", "first", "draw", "linked", "interval_us", "commits", "late_commits", "last_us")


def verified_links(event, batch):
    missing = [i for i, (_, logs) in enumerate(event["clicks"], 1) if not logs]
    if not missing:
        rows, _, _ = link(batch, event)
        assert len(rows) == 28
        return [int(row[23] != "") for row in rows]

    # One missing Luau trace prevents the strict reader join. Keep every
    # independent interval in this window and withhold all its reader links.
    assert (event["host"], event["launch"], batch, missing) == ("rune", 8, "second", [14])
    assert event["complete"] and event["exit_before_stop"] is None and event["tagged"]
    assert commands(event) and len(event["clicks"]) == 27
    num, den = event["ready"][:2]
    assert num > 0 and den > 0
    previous = event["visible"]
    last = event["marker_clock"][2]
    traces = list(event["initial"])
    for draw, (receipt, logs) in enumerate(event["clicks"], 1):
        lo, _, post, posted, display, color, witness, _, end = receipt
        assert last < lo <= post <= posted <= witness <= end
        assert display > max(previous, post) and color == 1 + draw % 2
        if draw >= 4:
            assert (post-previous)*num >= target_ns(event["launch"], draw)*den
        if logs:
            log, = logs
            assert log[2] == draw and log[5] == color and post < log[8] <= log[11] < witness
            traces.append(log)
        previous, last = display, end
    assert traces == event["all"]
    return [""] * 28


def analyze(event, batch):
    style = json.loads(gzip.decompress((SUBMIT/"sources.json.gz").read_bytes()))["payload/app/style.luau"].encode()
    speed = int(event["launch"] in (1, 2, 7, 8))
    assert style.count(b"animation_speed = 1,") == 1
    if speed == 0:
        style = style.replace(b"animation_speed = 1,", b"animation_speed = 0,")
    assert event["style"] == sha(style) and event["speed"] == speed
    links = verified_links(event, batch)
    num, den = event["ready"][:2]
    commits = [t for k, seq, t, *_ in event["metal"] if k == "commit"]
    assert commits == sorted(commits)
    for draw in range(3, 28):
        start = event["clicks"][draw-1][0][6]
        # Draws 3..26 end at the 24 warm posts. Draw 27 ends at stop request.
        end = event["clicks"][draw][0][2] if draw < 27 else event["stop_us"] * 1000*den//num
        length = (end-start)*num/(den*1000)
        assert length > 0 and (draw < 27 or length >= 1_200_000)
        offsets = [(t-start)*num/(den*1000) for t in commits if start < t < end]
        yield [event["host"], event["launch"], speed, event["first"], draw, links[draw], length,
               len(offsets), sum(t >= 500_000 for t in offsets) if draw == 27 else "",
               offsets[-1] if offsets else ""]


def table(directory, batches):
    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(FIELDS)
    for batch in batches:
        for event in records(directory, batch):
            data = list(analyze(event, batch))
            if batch != "pilot" or len(batches) == 1:
                writer.writerows(data)
    return out.getvalue()


def verify(directory, args):
    _, payload = manifest()
    if directory.name == "reader-instant":
        log = (directory/"build.log").read_text()
        rune, = re.findall(r"^([a-f0-9]{64})  .*?/rune$", log, re.MULTILINE)
        assert rune != payload["rune"]
        payload["rune"] = rune
    assert (directory/"payload.sha256").read_text() == "".join(
        f"{digest}  {name}\n" for name, digest in sorted(payload.items()))
    if args == ["--csv"]:
        print(table(directory, BATCHES), end="")
    elif args:
        print(table(directory, args), end="")
    else:
        assert table(directory, BATCHES) == (directory/"samples.csv").read_text()
        deploy, finish = [(directory/(s+".log")).read_text() for s in ("deploy", "finish")]
        assert all(name+": OK" in deploy and name+": OK" in finish for name in payload)
        assert all(label in finish for label in ("restored", "suspended", "released"))
        for batch in BATCHES:
            assert sha((directory/(batch+".jsonl")).read_bytes()) in (directory/(batch+".log")).read_text()
        print("Rebuilt warm intervals and post-input commits for", directory.name)


if __name__ == "__main__":
    if len(sys.argv) > 1:
        verify(RAW.parent/sys.argv[1], sys.argv[2:])
    else:
        for folder in (RAW, RAW.parent/"reader-instant"):
            verify(folder, [])
