"""Verify the saved GPUI picker runs without a GPU or the example project."""
import csv
import gzip
from hashlib import sha256
import json
from pathlib import Path
import re

kit = Path(__file__).resolve().parents[1]
raw = kit / "raw/unified-integrated"
frames = kit / "figures/unified-integrated"
expected = "ready inbox read draft armed cancelled picking inspected answer preview declined preview applied continued preview undone".split()
for name in ("first-gpui", "gpui", "repeat"):
    log = (raw / f"{name}.log").read_text()
    phases = re.findall(r'studio_window phase=(\w+) app="(\w+)" id="(\w*)"', log)
    assert [row[0] for row in phases] == expected
    assert all(app == "inbox" and target == "design" for _, app, target in phases[2:7])
    assert all(app == "inbox" and target == "release" for _, app, target in phases[7:])
    assert re.findall(r'live_detail="09:35" visible=(\w+)', log) == ["false", "true", "false"]
    assert "ticket_unchanged=true" in log and "draft_bytes=5->6 restored=true" in log
    assert "1 passed; 0 failed" in log
assert "6 passed; 0 failed" in (raw / "inspect-all.log").read_text()
assert "1 passed; 0 failed" in (raw / "files-final.log").read_text()
with gzip.open(raw / "inputs.json.gz", "rt") as f:
    sources = json.load(f)
assert sources["previous"].keys() == sources["unified"].keys()
for arm in ("previous", "unified"):
    assert ('command = "inspect-layout"' in sources[arm]["main.luau"]) == (arm == "unified")

with (raw / "frames.csv").open() as f:
    rows = list(csv.DictReader(f))
for name in "inbox-open inspected why preview applied inverse restored".split():
    group = [r for r in rows if r["name"] == name + ".png"]
    assert [r["run"] for r in group] == ["gpui-first", "gpui", "gpui-repeat"]
    assert len({r["first_1270_columns_sha256"] for r in group}) == 1
    for r in group:
        path = frames / (r["run"] + "-" + r["name"])
        if not path.exists():
            path = frames / r["name"]
        assert sha256(path.read_bytes()).hexdigest() == r["sha256"], path
print("GPUI Studio verified three journeys, seven frames each, and Explorer regression")
