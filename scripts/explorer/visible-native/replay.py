"""Check synthetic AX snapshots against private app receipts, offline."""
import json
from pathlib import Path

raw = Path(__file__).resolve().parents[1] / "raw/visible-native"


def verify(record, capture):
    mode = "unmark" if capture.endswith("unmark") else "direct"
    enhanced = "-" in capture
    revised = capture.startswith(("after-", "focus-"))
    host = record["engine"]
    assert record["alive"] and record["restored"] and record["code"] == 0
    assert record.get("finish", False) == (mode == "unmark")
    events = record["events"]
    phases = {item["step"]: item for item in events}
    assert all(item.get("front", True) and item.get("supportedLayout", True) for item in events)
    assert phases["restore-pointer"]["status"] == 0
    assert phases["press"]["status"] == phases["row-hit"]["status"] == 0
    start = phases.get("retry", phases["initial"])
    button, = [row for row in start["buttons"] if row["name"] == "Bea"]
    assert button["enabled"] and button["press"] and min(button["bounds"][2:]) > 0
    assert any(item.get("nameTimePreview") for item in events)
    hit = phases["row-hit"]
    if capture == "pilot":
        assert hit["same"] == (host == "gpui")
    else:
        assert (hit["depth"], hit["role"]) == ((0, "AXButton") if host == "gpui" else (1, "AXGroup"))
    for stage, names in [
        ("filtered", ["Bea"]), ("clear", ["Example", "Bea", "Kana"]),
        ("rows-mark", ["Example", "Bea", "Kana"]),
        ("rows-replace", ["Example", "Bea", "Kana"]), ("rows-commit", ["Kana"]),
    ]:
        assert [row["name"] for row in phases[stage]["buttons"] if row["name"] != "All"] == names
    receipts = record["receipts"]
    expected = ["select:b", "search:b", "search:", "search:仮名"]
    deleted = host == "gpui" or mode == "unmark"
    if deleted:
        expected.append("search:仮")
    assert [label for _, label in receipts] == expected, receipts
    for (when, _), lower, upper in zip(receipts, ["press", "b", "delete", "commit", "delete-final"],
                                       ["search-hit", "typed", "clear", "focus-commit", "after-delete"]):
        assert phases[lower].get("post", [phases[lower]["us"]])[0] <= when <= phases[upper]["us"]
    marks = [tuple(map(int, line.split()[1:])) for line in record["marks"]]
    assert [m[:3] for m in marks[:2]] == [(1, 0, 1), (2, 0, 2)]
    assert marks[2][:3] == ((3, -1, 0) if deleted else (3, 0, 2))
    assert [m[3:] for m in marks] == ([(1, 0), (2, 0), (2, 0)] if host == "gpui" else [(-1, 0)] * 3)
    role = "AXWindow" if host == "gpui" else "AXTextField"
    assert all(phases[step]["role"] == role for step in ("clicked", "typed", "focus-commit"))
    if host == "rune":
        assert phases["typed"]["characters"] == 1 and phases["filtered"]["fields"][0]["focused"]
    if host == "gpui" and not revised:
        assert phases["search-hit"]["role"] == "AXGroup"
        assert not any(row.get("fields") for row in events)
    else:
        assert phases["search-hit"]["role"] == "AXTextField"
        if enhanced:
            field, = start["fields"]
            assert field["role"] == "AXTextField" and field["named"] and not field["focused"]
            last = "仮" if deleted else "仮名"
            for stage, text, cursor in [
                ("filtered", "b", 1), ("rows-mark", "か" if host == "gpui" else "", 1),
                ("rows-replace", "かな" if host == "gpui" else "", 2), ("rows-commit", "仮名", 2),
                ("after-delete", last, len(last)),
            ]:
                field, = phases[stage]["fields"]
                assert field["focused"] and field["value"] == text and field["selection"] == [cursor, 0]
                assert field["named"] == (host == "gpui")
    if capture.startswith("focus-"):
        for stage in ("typed-sources", "commit-sources"):
            source = phases[stage]
            assert source["systemStatus"] == source["appStatus"] == 0
            assert source["system"] == source["app"] == role and source["windowStatus"] == -25205
    print(capture, host, "hit", phases["search-hit"]["role"], "app focus", role,
          "marked lengths", [m[2] for m in marks], "receipts", expected)


def manifest(name):
    return {path: digest for digest, path in (
        line.split() for line in (raw / f"{name}.sha256").read_text().splitlines()
    )}


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("run without -O to enable checks")
    before, after, focus = map(manifest, ("before", "after", "focus"))
    assert before.keys() == after.keys() == focus.keys()
    assert {path for path in before if before[path] != after[path]} == {"gpui-parallel"}
    assert {path for path in after if after[path] != focus[path]} == {"main.swift"}
    for name in ("pilot", "direct", "unmark", "before-direct", "before-unmark",
                 "after-direct", "after-unmark", "focus-unmark"):
        rows = [json.loads(line) for line in (raw / f"{name}.jsonl").read_text().splitlines()]
        assert [row["engine"] for row in rows] == ["gpui", "rune"]
        for row in rows:
            verify(row, name)
