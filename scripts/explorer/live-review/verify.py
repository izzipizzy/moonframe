"""Check recorded public exchanges and test-window observations without a UI."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def verify(path, snapshot=None):
    doc = json.loads(path.read_bytes())
    assert doc["exit"] == 0 and "1 passed" in doc["tail"]
    for name, expected in doc["sha256"].items():
        source = (ROOT / name).read_bytes() if snapshot is None else snapshot[name].encode()
        assert hashlib.sha256(source).hexdigest() == expected, name
    renderer = doc["renderer"]
    frame = {"gpui": "draw", "rune": "commit"}[renderer]
    requests = 0
    proposals = set()
    for phase in ("Refuse", "Apply", "Undo"):
        trial = doc["trials"][phase]
        exchanges = trial["exchanges"]
        requests += len(exchanges)
        assert all(s not in json.dumps(exchanges) for s in (
            "Schedule", "Create meeting", "draft", "2026-12-16", ".luau", "ui.text"))
        selected = {}
        for exchange in exchanges:
            key = "probe" if exchange["probe"] else exchange["request"]["method"]
            assert key not in selected
            selected[key] = exchange
        offer = selected["describe"]["reply"]["edit_site"]
        pick = selected["picked"]["reply"]
        key = "propose_site_undo" if phase == "Undo" else "propose_site"
        proposal = selected[key]
        ack = proposal["reply"]
        assert ack["proposed"] and ack["proposal"] not in proposals
        proposals.add(ack["proposal"])
        target = dict(owner=pick["owner"], action=pick["item"]["action"], id=pick["item"]["id"])
        assert all(proposal["request"][k] == v for k, v in target.items())
        assert pick["revision"] == proposal["request"]["revision"] == ack["revision"]
        assert selected["probe"]["reply"]["state"] == "queued"
        assert "confirmation" not in selected["probe"]["reply"]
        for read in ("probe", "outcome"):
            for name in ("proposal", "revision"):
                assert selected[read]["request"][name] == ack[name] == selected[read]["reply"][name]
        reply = selected["outcome"]["reply"]
        host = trial["host"]
        assert host["phase"] == phase and host["worker_turns"] > 0
        assert host["query_bytes"] == (11 if phase == "Undo" else 5)
        for moment in ("before", "after"):
            x, y, width, height = host[moment]["visible"]
            assert width > 0 and height > 0 and x >= 0 and y >= 0
            assert x + width <= 1760 and y + height <= 1080
        assert reply["presentation"] == "unsupported"
        if phase == "Refuse":
            assert not trial["result"]["verified"] and reply["state"] == "denied"
            assert not reply["written"] and "confirmation" not in reply
            assert host["after"]["visible"] == host["before"]["visible"]
            assert host["reload_turns"] == host["publish_turns"] == 0
            refused_revision = pick["revision"]
            original = host["before"]["visible"]
            identity = target
            continue
        assert trial["result"]["verified"] and reply["state"] == "loaded"
        assert target == identity
        assert host["after"][frame] > host["before"][frame]
        assert host["reload_turns"] > 0 and host["publish_turns"] > 0
        assert reply["written"] and reply["draw"] == "observed"
        current = selected["query"]["reply"]
        assert current["revision"] == reply["loaded_revision"] != ack["revision"]
        assert current["owner"] == target["owner"]
        assert all(current["item"][k] == target[k] for k in ("action", "id"))
        if phase == "Apply":
            change = proposal["request"]["change"]
            assert offer["intents"][change] == "Describe submission for a later time"
            assert reply["confirmation"] == dict(site=offer["site"], change=change,
                                                  intent=offer["intents"][change])
            assert pick["revision"] == refused_revision
            assert host["before"]["visible"] == original
            revised = host["after"]["visible"]
            assert revised[2] > original[2]
            applied = reply
        else:
            assert "confirmation" not in reply and "intents" not in offer
            assert pick["revision"] == applied["loaded_revision"] != applied["revision"]
            # Compare exact extents. A later inspection can shift the origin
            # fractionally while the same component draw remains current.
            repick = host["before"]["visible"]
            assert repick[2:] == revised[2:]
            assert [round(v) for v in repick[:2]] == [round(v) for v in revised[:2]]
            assert host["after"]["visible"] == original
    print(path.name, requests, "public exchanges verified")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--snapshot", type=Path, help="Check against archived inputs offline")
    parser.add_argument("runs", type=Path, nargs="+")
    args = parser.parse_args()
    inputs = json.loads(gzip.decompress(args.snapshot.read_bytes())) if args.snapshot else None
    for run in args.runs:
        verify(run, inputs)
