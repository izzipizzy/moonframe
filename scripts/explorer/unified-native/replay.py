"""Offline verification of the Rune Studio recordings using the saved Vision readback."""
import hashlib
import json
from pathlib import Path
import sys

evidence = Path(__file__).resolve().parents[1]
raw = Path(sys.argv[1]) if len(sys.argv) > 1 else evidence / "raw/unified-native"
frames = raw if len(sys.argv) > 1 else evidence / "figures/unified-native"
script = raw / "unified.json"
events = json.loads(script.read_text())
marks = {e["name"]: e["t"] for e in events if e.get("type") == "mark"}
marks["ordinary"] = marks["picked"]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def records(path):
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    items = {item["name"]: item for item in rows}
    assert len(items) == len(rows), "duplicate observations"
    return items


def text(frame, left=0, top=0, right=1280, bottom=840):
    return " ".join(line["text"] for line in frame["lines"]
                    if left <= line["x"] < right and top <= line["y"] < bottom)


def check_reader(name, seen):
    frame = seen[name]
    reader = text(frame, 0, 545, 235, 735)
    header = text(frame, 315, 0, 960, 60)
    regions = frame["regions"]
    if name == "ordinary":
        assert "Friday release" in reader and "Owen Bell" in reader and "Private map" not in reader
        assert "Open Friday release" in header
        assert all(regions[key] != seen["picked"]["regions"][key] for key in ("reader", "rows", "draft"))
        return
    assert "Map legend" in reader and "Mira Chen" in reader and "Open Map legend" in header, (name, reader, header)
    assert regions["reader"] == seen["open"]["regions"]["reader"], name
    edited = marks[name] >= marks["edited"]
    draft = "Private map revision" if edited else "Private map"
    assert draft in reader and "Private map" not in text(frame, 240), (name, reader)
    assert regions["draft"] == seen["edited" if edited else "open"]["regions"]["draft"], name
    assert (regions["draft"] != seen["open"]["regions"]["draft"]) == edited, name
    if name == "armed":
        assert "Choose a row" in header, header
    elif name == "open":
        assert "Inspecting Map legend" in header, header
    else:
        assert "Inspecting Friday release" in header, (name, header)
        assert "Friday release" in text(frame, 245, 65, 875, 115), name
        assert "release" in text(frame, 918, 106, 1275, 142), name


def check_below(frame, left, top, right, bottom):
    lines = {line["text"]: line["y"] for line in frame["lines"]
             if left <= line["x"] < right and top <= line["y"] < bottom}
    assert 10 < lines["09:35"] - lines["Friday release"] < 40, lines


def check_review(name, frame, seen):
    live = text(frame, 0, 144, 238, 530)
    chat = text(frame, 918, 144)
    stacked = name in ("applied", "edited", "inverse")
    if name != "ordinary":
        reference = seen["applied" if stacked else "open"]
        assert frame["regions"]["rows"] == reference["regions"]["rows"], (name, "rows")
        assert ("09:35" in live) == stacked, (name, live)
    if stacked:
        check_below(frame, 0, 144, 238, 530)
    if name == "why":
        assert "239 < 240" in chat and "hidden" in chat, chat
    elif name in ("preview", "fresh", "inverse"):
        original = text(frame, 255, 480, 515, 610)
        proposed = text(frame, 515, 480, 855, 610)
        assert "Friday release" in original and "Friday release" in proposed, (original, proposed)
        assert ("09:35" in original) == stacked and ("09:35" in proposed) != stacked, (original, proposed)
        assert "Checked Luau output" in text(frame, 245, 570, 855, 625)
        left = 255 if stacked else 515
        check_below(frame, left, 480, left + 260, 585)
        assert "Reject" in chat and ("Approve undo" if stacked else "Approve change") in chat, chat
    elif name in ("rejected", "applied", "restored"):
        status = {"rejected": "Rejected", "applied": "Applied", "restored": "Undone"}[name]
        assert status in chat, (name, chat)
        assert "Checked Luau output" not in text(frame, 245, 570, 855, 625)


def verify(raw, frames):
    ordinary = (raw / "ordinary.json").read_bytes()
    control = json.loads(ordinary)
    removed = [event for event in events if event not in control]
    assert removed == [{"t": 4.0, "x": 1080, "y": 30}]
    assert [event for event in events if event not in removed] == control
    runs = records(raw / "runs.jsonl")
    seen = records(raw / "ocr.jsonl")
    assert runs.keys() == seen.keys() == marks.keys()
    original, = runs["open"]["sources"]
    assert original["hide"] and not original["stack"]
    _, applied = runs["applied"]["sources"]
    assert applied["stack"] and not applied["hide"]
    for name, at in marks.items():
        run = runs[name]
        assert run["code"] == 0 and run["at"] == at and run["stats"], name
        assert run["script"] == digest(ordinary if name == "ordinary" else script.read_bytes())
        assert run["png"] == digest((frames / f"{name}.png").read_bytes()), name
        expected = [original]
        if at >= marks["applied"]:
            expected.append(applied)
        if name == "restored":
            expected.append(original)
        assert run["sources"] == expected, name
        check_reader(name, seen)
        check_review(name, seen[name], seen)
        print(name, "source, reader, draft, target and review verified")


def controls():
    seen = records(raw / "controls.jsonl")
    base, changed = seen["baseline"], seen["baseline-open"]
    assert "Private map" in text(base, 0, 660, 230, 730)
    assert "Owen Bell" in text(changed, 0, 545, 230, 730)
    assert changed["regions"]["reader"] != base["regions"]["reader"]
    assert "No layout found" in text(seen["no-target"], 315, 0, 960, 60)
    for name, run in records(raw / "no-target.jsonl").items():
        label = {"open": "no-target-open", "picked": "no-target"}[name]
        assert run["png"] == digest((frames / f"{label}.png").read_bytes())
        assert seen[label]["regions"] == base["regions"]
    print("earlier ordinary click and missing-target controls verified")
    assert records(raw / "pilot-ocr.jsonl") == records(raw / "ocr.jsonl")
    pilot, final = records(raw / "pilot-runs.jsonl"), records(raw / "runs.jsonl")
    assert pilot.keys() == final.keys()
    for name, run in pilot.items():
        for field in ("at", "code", "png", "sources", "script"):
            assert run[field] == final[name][field], (name, field)
    print("both builds produced identical snapshots and source transitions")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("run without -O to enable checks")
    if len(sys.argv) == 1:
        controls()
    verify(raw, frames)
