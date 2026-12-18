"""Read only retained, synthetic guest observations. Wall time in microseconds."""
from collections import Counter
import json
from pathlib import Path
import sys

def guard(row, phase, original):
    groups = [phase[name]["buttons"] for name in ("blocked", "ready")]
    for group in groups:
        assert [b["name"] for b in group] == ["Synchronize", "Synchronize", "Connect"]
        assert group[0]["enabled"] and group[0]["press"]
    assert [(g[1]["enabled"], g[1]["press"]) for g in groups] == [(False, False), (True, True)]
    assert groups[0][1]["bounds"] == groups[1][1]["bounds"]
    x, y, w, h = groups[1][1]["bounds"]
    assert (w, h) == (160 if original else 82, 28)
    for name in ("blocked", "ready"):
        assert phase[name + "-press"]["status"] == 0
        for offset, label in [(20.5, "inside"), (121, "outside")]:
            hit = phase[name + "-" + label]
            assert hit["point"] == [x + offset, y + h/2]
            assert hit["hitStatus"] == 0
            assert hit["hitTarget"] == hit["withinAXFrame"] == (offset < w)
        for offset in (81, 83):
            hit = phase[name + "-" + str(offset)]
            assert hit["status"] == 0 and hit["x"] == offset
            assert hit["belongs"] == (offset < w), hit
    assert phase["restore-pointer"]["status"] == 0
    actions = [s for s in row["observed"] if "begin" in s]
    receipts = []
    for stamp, event in row["receipts"]:
        prev = max((s for s in actions if s["begin"] <= stamp), key=lambda s: s["begin"])
        receipts.append((prev["step"], event["count"]))
        assert event["online"]
    assert receipts == [("connect", 0), ("ready-press", 1), ("ready-inside", 2), ("decoy", 102)]
    sample = row["sample"]
    line = int(y + h/2 - sample["rect"][1])
    rgb = [edge for edge in sample["edges"] if edge[0] <= line][-1][1:]
    assert rgb[-1] == rgb[-2] == rgb[-3]
    print(row["host"], "original" if original else "patched", w,
          "hit", [phase["ready-"+k].get("belongs", phase["ready-"+k].get("hitTarget"))
                  for k in ("inside", "81", "83", "outside")], "scan", [f"{v:06x}" for v in rgb], receipts)

def composition(row, phase):
    restore = phase["restore"]
    assert restore["source"] and restore["set"] and restore["status"] == restore["disable"] == 0
    assert all(e["front"] for e in row["observed"] if "front" in e)
    names = ("space", "return-1", "return-2", "us-return")
    assert all(phase[n]["jp"] for n in names[:3]) and not phase["us-return"]["jp"]
    base = phase["space"]["post"][0]
    events = [(phase[n]["post"][0]-base, n, "") for n in names]
    native = [(int(t)-base, name, value) for t, name, value in row["native"]]
    if row.get("hook"):
        for name in ("return-before", "return-after"):
            assert [v.split()[0] for _, k, v in native if k == name] == ["1", "2", "3"]
    receipts = [(t-base, "receipt", msg) for t, msg in row["receipts"] if t >= base]
    print(row["host"], row["mode"], "hook" if row.get("hook") else "plain")
    for stamp, name, value in sorted(events + native + receipts, key=lambda e: e[0]):
        print(f"  {stamp:9d} {name} {value}".rstrip())

def replay(folder):
    stage = {name: digest for digest, name in
             (line.split() for line in (folder / "stage-final.log").read_text().splitlines())}
    candidates = {name: digest for digest, name in
                  (line.split() for line in (folder / "candidates.sha256").read_text().splitlines())}
    guest = {s.split()[1]: s.split()[0] for s in (folder / "guest.log").read_text().splitlines()
             if s and len(s.split()[0]) == 64}
    counts = Counter()
    scans = {}
    for file in sorted(folder.glob("*.jsonl")):
        for line in file.read_text().splitlines():
            row = json.loads(line)
            if row.get("exit") != 0 or not row.get("alive"):
                print(file.name, "incomplete", row.get("error", row.get("exit")))
                continue
            phase = {s["step"]: s for s in row["observed"]}
            assert row["start"] < row["ended"]
            original = row["binary"] == stage[row["host"] + "-original"]
            if not row["observerReady"] or row["observerStatus"] != 0:
                assert original and row["mode"] == "paced" and row["observerStatus"] == 3
                print(file.name, row["host"], "no matching single window, no screen data")
            if not original:
                assert row["binary"] == candidates[row["host"] + "-parallel"]
            assert row["driver"] == guest["probe"]
            if row.get("hook"):
                assert row["hook"] == guest["Return.dylib"]
            if row["mode"] == "guard":
                assert row["fixture"] == stage["guard.luau"]
                guard(row, phase, original)
                frame = phase["ready"]["buttons"][1]["bounds"]
                mid = int(frame[1] + frame[3]/2 - row["sample"]["rect"][1])
                scan = [line for line in row["sample"]["edges"] if line[0] <= mid][-1][1:]
                assert scan == scans.setdefault(row["host"], scan)
            else:
                assert row["fixture"] == stage["ime.luau"]
                print(file.name, "converted" if any(m.get("edit") == "感じ" for _, m in row["receipts"]) else "no conversion")
                composition(row, phase)
                if not original:
                    events = [(int(t), k, v) for t, k, v in row["native"]]
                    def values(key):
                        return [v for _, k, v in events if k == key]
                    assert values("return-before") == ["1 1 0 2", "2 1 0 2", "3 1 -1 0"]
                    assert values("return-after") == ["1 1 0 2", "2 1 -1 0", "3 1 -1 0"]
                    start, stop = [t for t, k, v in events if k in ("return-before", "return-after")
                                   and v.startswith("2 ")]
                    during = [(k, v) for t, k, v in events if start <= t <= stop]
                    if row["host"] == "gpui":
                        assert values("return-context") == ["true", "true"]
                        assert ("insert", "(2, None)") in during
                        assert "return-command" not in [k for _, k, _ in events]
                    else:
                        assert ("preedit", "(0, None)") in during and ("commit", "6") in during
                        assert values("return-composing") == ["false"]
                        assert [t for t, k, v in events if k == "return-window" and v == "Pressed"
                                and t < phase["us-return"]["post"][0]] == []
                        assert values("return-window").count("Pressed") == 1
                    late = [(t, m) for t, m in row["receipts"] if t >= phase["space"]["post"][0]]
                    assert [m for t, m in late] == [{"edit": "感じ"}, {"submit": "感じ"}]
                    assert start <= late[0][0] < phase["us-return"]["post"][0] <= late[1][0]
            counts[row["host"], row["mode"], original] += 1
    for host in ("gpui", "rune"):
        for original in (True, False):
            assert counts[host, "guard", original]
        for mode in ("quick", "paced"):
            assert counts[host, mode, False]
    print(counts)

if __name__ == "__main__":
    replay(Path(sys.argv[1]))

