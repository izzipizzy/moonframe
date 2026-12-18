"""Exclude unrelated test registrations in the private workspace only."""
from pathlib import Path
import hashlib
import re
import shutil
import sys

from stage import ROOT, COLLECT, instrument

TARGETS = {
    "moonframe-core": "workspace/capture/collect/tests/scale.rs",
    "moonframe": "e2e/inbox/scale.rs",
    "moonframe-rune": "tests/inbox/scale.rs",
}


def focus(work):
    work = work.resolve()
    assert not work.is_relative_to(ROOT)
    scratch = work / "project"
    assert (scratch / COLLECT).resolve().is_relative_to(scratch.resolve())
    (scratch / COLLECT).write_text(instrument((ROOT / COLLECT).read_text()))
    for name, study in TARGETS.items():
        original = ROOT / "crates" / name
        crate = scratch / "crates" / name
        if crate.is_symlink():
            assert crate.resolve() == original.resolve()
            crate.rename(work / (name + "-original"))
            shutil.copytree(original, crate)
        assert crate.resolve().is_relative_to(work)
        changed = 0
        for path in sorted((crate / "src").rglob("*.rs")):
            assert path.resolve().is_relative_to(crate)
            if path == crate / "src" / study:
                continue
            source = path.read_text()
            focused, count = re.subn(r"(?m)^( *)#\[(?:gpui_kit::)?test\]$", r"\1#[cfg(any())]", source)
            if count:
                path.write_text(focused)
                changed += count
        print(name, changed, "registrations excluded")
        assert changed > 0
        test = crate / "src" / study
        assert test.read_bytes() == (original / "src" / study).read_bytes()
        print(study, hashlib.sha256(test.read_bytes()).hexdigest())


if __name__ == "__main__":
    focus(Path(sys.argv[1]))
