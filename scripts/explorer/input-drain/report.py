"""Verify the archived Rune builds and compare every focused test by identity."""
import gzip
from hashlib import sha256
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/input-drain"
PIN = "a8ca769b944598e179f33cc6843629b90e6ca831"


def require(value, label):
    if not value:
        raise ValueError(label)


def passed(text):
    rows = re.findall(r"^test (\S+) \.\.\. ok$", text, re.M)
    totals = re.findall(r"^test result: ok\. (\d+) passed; 0 failed; 0 ignored;", text, re.M)
    require(totals == [str(len(rows))] and len(set(rows)) == len(rows) > 0, "test accounting")
    require("FAILED" not in text, "failed case")
    return set(rows)


def compare(before, after, patch):
    tests = set(re.findall(r"^\+fn (\w+)\(\) \{", patch, re.M))
    expected = {"runtime::restart_tests::" + name for name in tests}
    expected.add("hot::tests::restart_press_waits_for_handler_replacement")
    require(len(expected) > 1 and before.isdisjoint(expected), "new tests")
    require(after == before | expected, "control parity or missing candidate case")
    return {"control": len(before), "candidate": len(after), "new": len(expected)}


def groups(raw=RAW):
    paths = set()
    for entry in (raw / "SHA256SUMS").read_text().splitlines():
        digest, name = entry.split("  ", 1)
        require(Path(name).name == name and name not in paths, name)
        paths.add(name)
        require(sha256((raw / name).read_bytes()).hexdigest() == digest, name)
    require(paths == {p.name for p in raw.iterdir() if p.name != "SHA256SUMS"}, "raw inventory")
    meta = json.loads((raw / "runs.json").read_text())
    require(meta["pin"] == PIN, "revision")
    for name, digest in meta["sources"].items():
        require(sha256((HERE / name).read_bytes()).hexdigest() == digest, name)

    def read(label):
        path = raw / (label + ".log.gz")
        return gzip.decompress(path.read_bytes()).decode()

    for run in meta["attempts"]:
        require(run["marker"] in read(run["name"]), run["name"])
    final = passed(read("final"))
    regular = passed(read("default"))
    require(regular == {name for name in final if not name.startswith("hot::")}, "default feature parity")
    return compare(passed(read("control")), final, (HERE / "rune.patch").read_text())


if __name__ == "__main__":
    print(json.dumps(groups(), sort_keys=True))
