"""Select clean reader version, optionally adding the same serial clocks."""
import argparse
import difflib
import gzip
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from probe import FIELDS, FILES, HERE, ROOT, probes
from stage import stage, TEST

DIR = HERE.parent / "raw/reader-replay"
PATCH = HERE / "candidate.patch"


def diff(old, new):
    return "".join(difflib.unified_diff(old.splitlines(True), new.splitlines(True),
                                        "a/" + FIELDS, "b/" + FIELDS))


def version(work, name):
    return json.loads(gzip.decompress((work / name).read_bytes()))


def prepare(work, arm, profile):
    root = work.resolve()
    assert __debug__ and not root.is_relative_to(ROOT)
    if not (root / "crates").exists():
        stage(root)
    assert (root / TEST).read_text() == (HERE.parent / "replay-stages/worker.rs").read_text()
    if (DIR / "sources.json.gz").exists():
        inputs = version(DIR, "sources.json.gz")
        original, updated = [inputs[k + "/" + FIELDS] for k in ("baseline", "candidate")]
        assert (ROOT / FIELDS).read_text() in (original, updated)
    else:
        original, updated = [(root.parent / k).read_text() for k in ("before.rs", "after.rs")]
        assert original == (ROOT / FIELDS).read_text()
    assert diff(original, updated) == PATCH.read_text()
    files = {k: (ROOT / k).read_text() for k in FILES}
    files[FIELDS] = original if arm == "baseline" else updated
    if profile:
        files = probes(files, arm)
    for k, content in files.items():
        path = root / k
        assert path.resolve().is_relative_to(root)
        if path.read_text() != content:
            path.write_text(content)
    print(arm, "instrumented" if profile else "clean", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("arm", choices=("baseline", "candidate"))
    parser.add_argument("--profile", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    prepare(args.root, args.arm, args.profile)
