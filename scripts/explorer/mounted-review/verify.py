"""Check complete transcripts and their inputs. Exclude failed development pilots."""
import argparse
import gzip
import json
from pathlib import Path

import review


def verify(path, snapshot):
    def read(name):
        if snapshot is None:
            return (review.ROOT / name).read_bytes()
        return snapshot[name].encode()


    record = json.loads(path.read_bytes())
    request = record["request"]
    if snapshot is None:
        assert request == review.request()
    assert request["proposal"] == review.PROPOSAL
    assert request["target"] == review.TARGET
    assert set(request["inputs_sha256"]) == set(review.INPUTS)
    for name, sha in request["inputs_sha256"].items():
        assert review.digest(read(name)) == sha, name
    original = read(review.TARGET)
    literal = json.dumps(review.OLD).encode()
    assert original.count(literal) == 1
    candidate = original.replace(literal, json.dumps(review.NEW).encode())
    assert review.digest(candidate) == request["candidate_sha256"]
    for f, sha in record["sha256"].items():
        assert review.digest(read(f)) == sha, f
    assert record["returncode"] == 0 and "1 passed" in record["output"]
    events = []
    for line in record["output"].splitlines():
        for kind in ("mounted_review", "mounted_draw"):
            if kind + " {" in line:
                events.append((kind, json.loads(line.rsplit(kind + " ", 1)[1])))
    renderer = record["renderer"]
    if record["mode"] == "relay":
        receipt = record["relay"][f"live-{renderer}-apply.json"]
        approve = receipt["decision"] == "approve"
        phases = [("Apply", approve)]
        if approve:
            phases.append(("Undo", True))
    else:
        assert record["mode"] == "scripted"
        phases = [("Refuse", False), ("Apply", True), ("Undo", True)]
    assert len(events) == 2 * len(phases)
    for i, (phase, approved) in enumerate(phases):
        (first, attempt), (second, draw) = events[2*i:2*i+2]
        assert first == "mounted_review" and second == "mounted_draw"
        assert attempt["renderer"] == renderer and attempt["phase"] == phase
        assert attempt["approved"] is approved
        assert attempt["query_bytes"] == (9 if phase == "Undo" else 4)
        assert draw["label"] == (review.NEW if approved and phase == "Apply" else review.OLD)
        if approved:
            assert draw["revision"] != attempt["revision"]
        if phase == "Undo":
            assert attempt["revision"] != events[2*i-1][1]["revision"]
        if record["mode"] == "relay":
            stage = "restore" if phase == "Undo" else "apply"
            actual = record["relay"][f"live-{renderer}-{stage}.json"]
            assert actual["revision"] == attempt["revision"]
            assert actual["decision"] == ("approve" if approved else "refuse")
            assert actual["proposal"] == review.PROPOSAL
        for x, y, width, height in (draw["before"], draw["visible"]):
            assert x >= 0 and y >= 0 and width > 0 and height > 0
            assert x + width <= 1760 and y + height <= 1080
        print(path.name, phase, approved, attempt["preview_us"], draw["through_draw_us"],
              draw["reopened"], draw["before"][2], draw["visible"][2])


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Use python3 without -O")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", type=Path)
    parser.add_argument("files", type=Path, nargs="+")
    args = parser.parse_args()
    sources = None
    if args.snapshot:
        sources = json.loads(gzip.decompress(args.snapshot.read_bytes()))
    for filename in args.files:
        verify(filename, sources)
