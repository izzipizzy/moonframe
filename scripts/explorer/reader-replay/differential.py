"""Add the original scan beside the new one in the private test workspace only."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from prepare import DIR, FIELDS, HERE, ROOT, version

root = Path(sys.argv[1]).resolve()
dest = (root / FIELDS).resolve()
if not __debug__ or not dest.is_relative_to(root) or root.is_relative_to(ROOT):
    raise SystemExit("use an isolated temporary workspace with assertions enabled")
snapshot = version(DIR, "sources.json.gz")
old = snapshot["baseline/" + FIELDS]
new = snapshot["candidate/" + FIELDS]
assert dest.read_text() == new
method = old[old.index("    fn table("):old.index("    /// Where the element was built")]
test = (HERE / "differential.rs").read_text()
new = new.replace("    fn table(", "    #[cfg(test)]\n" + method.replace("fn table(", "fn reference(")
                  + "    fn table(", 1)
dest.write_text(new[:new.rindex("}")] + test + "}\n")
