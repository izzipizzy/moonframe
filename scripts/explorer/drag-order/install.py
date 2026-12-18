"""Register one test in an isolated input-drain staging tree."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
arm = sys.argv[2]
if arm not in ("base", "candidate") or not (root / ".drain-copy").is_file() or (root / ".git").exists():
    raise SystemExit("use an isolated input-drain copy and base or candidate")
src = root / "crates/rune/src"
if arm == "candidate":
    if "fn paced_target(" not in (src / "window/draw.rs").read_text():
        raise ValueError("missing candidate patch")
elif "fn paced_target(" in (src / "window/draw.rs").read_text():
    raise ValueError("expected the unmodified draw path")
test = Path(__file__).with_name("order.rs").read_text()
if arm == "base":
    test = test.replace("rt.paced_target(true, Wait)", "Wait.target()")
file = src / "runtime/drag_order.rs"
file.write_text(test.replace("CANDIDATE", str(arm == "candidate").lower()))
module = src / "runtime.rs"
if "mod drag_order;" not in module.read_text():
    with module.open("a") as stream:
        stream.write('\n#[cfg(all(test, target_os = "macos"))]\nmod drag_order;\n')
