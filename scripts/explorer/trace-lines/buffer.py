"""Generate a diff for the private, instrumented Rune tree. Never edit it in place."""
from difflib import unified_diff
from pathlib import Path
import re
import sys


def buffered(statement):
    match = re.fullmatch(r'eprintln!\("drain \{\} (pace|guard|press|early) \{\}", (.+)\);', statement)
    if not match:
        raise ValueError("unexpected trace format")
    kind, args = match.groups()
    return ('{ let line = format!("drain {} ' + kind + ' {}\\n", ' + args +
            '); let _ = std::io::Write::write_all(&mut std::io::stderr().lock(), line.as_bytes()); }')


def patch(root):
    seen = []
    changes = []
    for file in ("platform/display_link.rs", "runtime/frame.rs", "runtime/input/action.rs"):
        name = "crates/rune/src/" + file
        old = (root / name).read_text().splitlines(keepends=True)
        new = old.copy()
        for i, line in enumerate(old):
            if 'eprintln!("drain ' in line:
                statement = line.strip()
                seen.append(statement.split()[2])
                new[i] = line.replace(statement, buffered(statement))
        changes.extend(unified_diff(old, new, "a/" + name, "b/" + name))
    if sorted(seen) not in (["pace", "press"], ["early", "guard", "pace", "press"]):
        raise ValueError("expected a fresh drain-window instrumented tree")
    return "".join(changes)


if __name__ == "__main__":
    print(patch(Path(sys.argv[1])), end="")
