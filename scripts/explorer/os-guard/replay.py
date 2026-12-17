"""Read retained guest records only. Times in microseconds unless labeled."""
from collections import Counter
import json
from pathlib import Path
import sys


def axis(row):
    phases = {obs["step"]: obs for obs in row["observed"]}
    blocked, ready = (phases[name]["buttons"] for name in ("blocked", "ready"))
    for group in (blocked, ready):
        assert [b["name"] for b in group] == ["Synchronize", "Synchronize", "Connect"]
        assert group[0]["enabled"] and group[0]["press"]
    assert [group[1]["bounds"] for group in [blocked, ready]] == [blocked[1]["bounds"]] * 2
    for state in ("blocked", "ready"):
        for kind in ("inside", "outside"):
            hit = phases[state + "-" + kind]
            assert hit["point"][0] - blocked[1]["bounds"][0] == (20.5 if kind == "inside" else 121)
    steps = [obs for obs in row["observed"] if "begin" in obs]
    deliveries = []
    for stamp, value in row["receipts"]:
        last = max((s for s in steps if s["begin"] <= stamp), key=lambda s: s["begin"])
        deliveries.append([last["step"], stamp - last["begin"], value["count"], value["online"]])
    x, y, width, height = ready[1]["bounds"]
    sample = row["sample"]
    boundary = None
    if sample.get("edges"):
        rel_y = int(y + height / 2 - sample["rect"][1])
        colors = [edge for edge in sample["edges"] if edge[0] <= rel_y]
        if colors:
            boundary = [rel_y, *[f"{c:06x}" for c in colors[-1][1:]]]
    return dict(size=[width, height], flags=[[b["enabled"], b["press"]] for b in (blocked[1], ready[1])],
                press_status=[phases[s+"-press"]["status"] for s in ("blocked","ready")],
                hits=[phases[s+"-"+k].get("hitTarget") for s in ("blocked","ready") for k in ("inside","outside")],
                center_scan=boundary, deliveries=deliveries)


def composition(row):
    phases = {obs["step"]: obs for obs in row["observed"]}
    restore = phases["restore"]
    assert restore["source"] and restore["set"] and restore["status"] == restore["disable"] == 0
    assert all(e["front"] for e in phases.values() if "front" in e)
    names = ["space", "return-1", "return-2", "us-return"]
    keys = [phases[name]["post"][0] for name in names]
    assert phases["selected"]["jp"] and all(phases[n]["jp"] for n in names[:3])
    assert not phases["us-return"]["jp"]
    base = keys[0]
    screen = row["sample"]
    changes = []
    if screen.get("changes"):
        a, epoch, b = screen["anchor"]
        changes = [[round(t + epoch - (a+b)/2 - base), n, x, y, r, bottom, longest]
                   for t, n, x, y, r, bottom, longest in screen["changes"][1:] if n >= 40]
    return dict(key_us=[k - base for k in keys],
                receipts=[[stamp - base, value] for stamp, value in row["receipts"]],
                visible_deltas=changes)


def replay(folder):
    counts = Counter()
    for path in sorted(folder.glob("*.jsonl")):
        for line in path.read_text().splitlines():
            row = json.loads(line)
            tag = path.stem, row["host"], row["mode"]
            if row.get("exit") != 0 or not row.get("alive"):
                print(*tag, "incomplete", row.get("error",row.get("exit")))
                continue
            assert row["start"] < row["ended"]
            result = axis(row) if row["mode"] == "guard" else composition(row)
            print(*tag, json.dumps(result, ensure_ascii=False))
            counts[tag[1:]] += 1
    if not counts:
        raise ValueError("no complete runs")
    print(counts)


if __name__ == "__main__":
    replay(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]/"raw/os-guard")
