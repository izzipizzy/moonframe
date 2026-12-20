"""Reuse the previous two experiments' staging and checked traversal code."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
OLD = HERE.parent / "reader-hosts"
PAIRED = HERE.parent / "reader-paired"
FIELDS = "crates/moonframe-core/src/read/fields.rs"
MODULE = "crates/moonframe-core/src/module.rs"
DRIVER = "crates/moonframe-app/examples/window_agent.rs"


def probe(source):
    start = source.index("        let tree = self.run_view(app)?;")
    end = source.index("        self.checked = read.checked;", start)
    return source[:start] + (HERE / "probe.rs").read_text() + source[end:]


if __name__ == "__main__":
    # Load previous scripts in separate namespaces. Neither is modified.
    import runpy
    path = Path(sys.argv[1]).resolve()
    old = runpy.run_path(str(OLD / "stage.py"))
    old["prepare"](path, "candidate")
    sys.path.insert(0, str(PAIRED))
    from inject import inputs, changes
    fields = changes(inputs())[FIELDS]
    for name, text in [(FIELDS, fields), (MODULE, probe((ROOT / MODULE).read_text()))]:
        target = path / name
        assert target.resolve().is_relative_to(path)
        target.write_text(text)
