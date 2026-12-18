"""Offline validation. Read only sanitized traces, or pass two fresh comparison logs."""
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import re
import shlex
import sys

here = Path(__file__).resolve().parent
raw = here.parent / "raw/native-geometry"
controls = ["original", "prior", "refined"]

def arms(path, expected, test):
    lines = path.read_text().split("\nARM ")
    digest = lines.pop(0).split()[0]
    assert re.fullmatch("[0-9a-f]{64}", digest)
    assert [s.splitlines()[0] for s in lines] == expected
    for block in lines:
        name, body = block.split("\n", 1)
        assert body.count("test result: ok. 1 passed; 0 failed;") == 1
        assert body.count(test + " ... ") == 1
        yield name, body.replace(test + " ... ", "").splitlines()

def gpui(path):
    result = {}
    for arm, lines in arms(path, controls, "test e2e::geometry::geometry_activation"):
        fields = [shlex.split(s) for s in lines if s.startswith(("GEOM ", "DELIVERY "))]
        assert len(fields) == 16
        hits, ax, pointer = "", "", ""
        for g, d in zip(fields[::2], fields[1::2]):
            assert g[1:4] == d[1:4]
            assert g[8] in ("true", "false")
            hits += "1" if g[8] == "true" else "0"
            ax += d[4] or "-"
            pointer += d[5] or "-"
        assert fields[0][4:8] == ["0", "0", "320" if arm == "original" else "96", "56"]
        assert fields[8][4:8] == (["0", "-32", "320", "32"] if arm == "original" else ["0", "64", "320", "64"])
        assert pointer == "TNS-TSTD"
        assert ax == ("TTSS-SSD" if arm == "refined" else "NN--NSSD")
        assert hits == ("10111111" if arm == "original" else "10100101")
        result[arm] = dict(hits=hits, activation=ax, pointer=pointer)
    return result

def rune(path):
    results = {}
    reference = {}
    for arm, lines in arms(path, controls + ["affine"], "test tests::geometry::geometry_scroll"):
        counts = defaultdict(Counter)
        actions = defaultdict(list)
        offsets = defaultdict(list)
        samples = defaultdict(list)
        for line in lines:
            if line.startswith("ACTION "):
                _, case, key, accepted, received = line.split()
                actions[case].append((key, accepted, int(received)))
            if line.startswith("SCROLL "):
                _, case, offset, changes, value, *_ = line.split()
                assert changes == ('["scroll"]' if offsets[case] else "[]")
                assert value == f"Some({float(offset)})"
                offsets[case].append(int(offset))
            if line.startswith("GRID "):
                _, case, offset, x, pointer, live, full = line.split()
                assert int(offset) == offsets[case][-1]
                assert len(pointer) == len(live) == len(full) == 50
                samples[case].append((x, pointer))
                for p, a, f in zip(pointer, live, full):
                    counts[case]["samples"] += 1
                    if a != f:
                        counts[case]["incremental_vs_fresh"] += 1
                    if p != a:
                        counts[case]["mismatch"] += 1
                        counts[case]["extra" if p == "." else "miss" if a == "." else "other_row"] += 1
        assert set(counts) == {"Plain", "Zoom", "Turn", "Group", "Skipped"}
        for case, points in samples.items():
            assert actions[case] == [("b0", "true", 1), ("b4", "true", 5)]
            assert offsets[case] == [0, 60, 120, 0]
            assert [int(x) for x, _ in points] == [73, 111, 173, 233, 269] * 4
            assert points[:5] == points[-5:]
            assert points == reference.setdefault(case, points)
            assert counts[case]["incremental_vs_fresh"] == 0
            assert counts[case]["samples"] == 1000
            if arm == "affine" or (arm == "refined" and case in ("Plain", "Zoom")):
                assert counts[case]["mismatch"] == 0
            else:
                assert counts[case]["mismatch"] > 0
        results[arm] = counts
    assert results["original"] == results["prior"]
    return results

if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions required. Run without -O.")
    if len(sys.argv) == 1:
        for line in (raw / "evidence.sha256").read_text().splitlines():
            digest, name = line.split("  ", 1)
            assert hashlib.sha256((here.parent / name).read_bytes()).hexdigest() == digest, name
        assert "error[E0433]" in (raw / "rune1.log").read_text()
        assert (raw / "rune-run2.log").read_text().count("test result: ok. 1 passed;") == 3
        files = [raw / "gpui-run1.log", raw / "rune-run3.log"]
    else:
        files = list(map(Path, sys.argv[1:]))
    gpui_file, rune_file = files
    result = dict(gpui=gpui(gpui_file), rune=rune(rune_file))
    if len(sys.argv) == 1:
        assert json.loads((raw / "summary.json").read_text()) == result
    print(json.dumps(result, indent=2))

