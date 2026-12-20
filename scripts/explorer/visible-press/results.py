"""Summarize only test controls, using request boundaries on the guest clock."""
import json
from pathlib import Path
import sys

def read(path):
    for line in Path(path).read_text().splitlines():
        if line.startswith("{"):
            yield json.loads(line)

def analyze(r):
    rows = r.get("events", [])
    events = {e["step"]:e for e in rows}
    summary = {k:r.get(k) for k in ("engine","mode","policy","code")}
    summary["vo"] = [r["initial"]["vo"], r["final"]["vo"]]
    summary["receipt"] = {e["step"]:[] for e in rows if "begin" in e}
    summary["hit"] = {e["step"]:e["hit"] for e in rows if "hit" in e}
    summary["same"] = {e["step"]:e["same"] for e in rows if "same" in e}
    summary["first"] = {}
    for step, event in events.items():
        if "buttons" in event:
            buttons = {b["name"]:b for b in event["buttons"]}
            summary["first"][step] = buttons.get("First",{}).get("bounds")
    if "failure" in events:
        summary["failure"] = events["failure"]["reason"]
    for t, name in r.get("receipts", []):
        start = next((e for e in reversed(rows) if e.get("begin",t+1) <= t),None)
        key = start["step"] if start else "unattributed"
        summary["receipt"].setdefault(key,[]).append(name)
    return summary

if __name__ == "__main__":
    for path in sys.argv[1:]:
        for record in read(path):
            print(json.dumps(analyze(record),separators=(",",":")))
