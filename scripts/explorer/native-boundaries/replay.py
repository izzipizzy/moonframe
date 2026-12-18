"""Replay the observed point tests, guard invariants and editor receipts."""
from pathlib import Path
import json
import re
import sys

directory = Path(sys.argv[1])
for engine in ("gpui", "rune"):
    source = (directory / (engine + "-pair.log")).read_text()
    _, baseline, patched = re.split(r"^ARM (?:original|clipped)$", source, flags=re.MULTILINE)
    controls = []
    for clipped, arm in enumerate([baseline, patched]):
        assert "test result: ok. 2 passed" in arm
        hits = re.findall(r"CONSUMER online=(true|false) bounds=(.*?) hit20.5=(\w+) hit81=(\w+) hit83=(\w+) hit121=(\w+)", arm)
        assert {row[0] for row in hits} == {"true", "false"}
        for _, _, inner, edge, outer, far in hits:
            assert inner == edge == "true"
            assert outer == far == ("false" if clipped else "true")
        draw, = [json.loads(s) for s in re.findall(r"GUARD_VISIBILITY (.+)", arm)]
        assert draw["before_renderer_commit"]["result"] == "stale"
        geometry = []
        for phase in ("blocked", "ready"):
            d = draw[phase]
            assert d["rect"][2] == 160 and d["ancestor_clipped_rect"][2] == 82
            geometry.append((d["rect"], d["ancestor_clipped_rect"], d["inside"], d["clipped_out"]))
        controls.append((geometry, draw["after_inspection"]))
        assert "|edit=感じ|submit=感じ" in arm
        if engine == "gpui":
            assert all(s in arm for s in ["marked_utf16=Some(0..3)", "marked_utf16=Some(0..2)", "marked_utf16=None"])
        else:
            assert all(s in arm for s in ["Some((9, 9))", "Some((6, 6))", "no_receipt=true", "commit+enter editor_utf8=None"])
            assert "DEEPEST 81 (true, Some((Label" in arm
            assert ("DEEPEST 83 (true, Some((Label" in arm) != bool(clipped)
        print(engine, "clipped" if clipped else "original", hits, draw["after_inspection"])
    assert controls[0] == controls[1]

