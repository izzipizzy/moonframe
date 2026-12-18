"""Reduce the VM trace. Only the test's six labels are ever logged."""
import json
from pathlib import Path
import sys

def analyze(record):
    rows = record.get("events", [])
    summary = {"engine":record["engine"], "mode":record["mode"], "code":record.get("code"),
               "vo": [record["initial"]["vo"], record["final"]["vo"]], "receipt":{}, "hit":{}}
    for e in rows:
        key = e["step"]
        if "begin" in e:
            summary["receipt"][key] = []
        if "hit" in e:
            summary["hit"][key] = e["hit"]
        if "buttons" in e:
            summary[key] = {b["name"]: b["bounds"] for b in e["buttons"]}
        if "voRunning" in e or key == "failure":
            summary[key] = {k:v for k,v in e.items() if k not in ("us","step")}
    for at, label in record.get("receipts", []):
        candidates = [e for e in rows if e.get("begin",at+1) <= at]
        key = candidates[-1]["step"] if candidates else "unattributed"
        summary["receipt"].setdefault(key,[]).append(label)
    return summary

def read(path):
    for line in Path(path).read_text().splitlines():
        if line.startswith("{"):
            yield json.loads(line)

if __name__ == "__main__":
    for path in sys.argv[1:]:
        for record in read(path):
            print(json.dumps(analyze(record), ensure_ascii=False))
