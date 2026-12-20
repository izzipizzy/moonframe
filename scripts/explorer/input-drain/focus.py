"""Limit codegen to the input study in a private Rune copy. No changes to library logic."""
from pathlib import Path
import re
import sys

KEEP = {
    "hot.rs",
    "platform/display_link.rs",
    "runtime/on_key_tests.rs",
    "runtime/restart_tests.rs",
    "runtime/tests/app_ime.rs",
    "runtime/tests/pointer_drag.rs",
    "runtime/tests/window_wake.rs",
    "runtime/timer_wake_tests.rs",
}


def focus(work):
    if not (work / ".drain-copy").is_file() or (work / ".git").exists():
        raise ValueError("expected a private staging directory")
    src = work / "crates/rune/src"
    count = 0
    for path in sorted(src.rglob("*.rs")):
        if not path.resolve().is_relative_to(work):
            raise ValueError(path)
        if path.relative_to(src).as_posix() in KEEP:
            continue
        text, n = re.subn(r"(?m)^(\s*)#\[test\]", r"\1#[cfg(any())]", path.read_text())
        if n:
            path.write_text(text)
            count += n
    print("excluded test registrations", count)


if __name__ == "__main__":
    focus(Path(sys.argv[1]).resolve())

