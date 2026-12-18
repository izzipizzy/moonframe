"""Isolate serial worker time and the table portion of checked node conversion."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
STAGES = HERE.parent / "replay-stages"
sys.path.insert(0, str(STAGES))
import instrument
from stage import ROOT, JOB

FIELDS = "crates/moonframe-core/src/read/fields.rs"
FILES = [k for k in instrument.INSTRUMENTED if k != instrument.PARALLEL] + [FIELDS]


def probes(original, arm):
    assert arm in ("baseline", "candidate")
    # Share the earlier clock boundaries only. The helper never enters either build.
    files = instrument.probes({**original, instrument.PARALLEL: (STAGES / "parallel.rs").read_text()})
    del files[instrument.PARALLEL]

    def swap(path, old, new):
        assert files[path].count(old) == 1, (path, old)
        files[path] = files[path].replace(old, new)

    swap(JOB, "let library = Library::from_snapshot(self.library)",
         'assert!(!cfg!(debug_assertions));\n        eprintln!("reader_mode ' + arm +
         ' release");\n        let library = Library::from_snapshot(self.library)')
    swap(instrument.MODULE, "[u128; 5]", "[u128; 7]")
    swap(instrument.MODULE, "[0; 5]", "[0; 7]")
    assert files[JOB].count("[0; 5]") == 1
    swap(JOB, "[0; 5]", "[0; 7]")
    swap(JOB, "[0;5]", "[0;7]")
    swap(FIELDS, "Value::Table(table) => Self::table(table, cx, keys),", """Value::Table(table) => {
                let start = std::time::Instant::now();
                let result = Self::table(table, cx, keys);
                crate::module::clock(5, start.elapsed().as_nanos());
                crate::module::clock(6, 1);
                result
            },""")
    return files


if __name__ == "__main__":
    root = Path(sys.argv[1]).resolve()
    assert not root.is_relative_to(ROOT) and __debug__
    files = probes({k: (root / k).read_text() for k in FILES}, sys.argv[2])
    for path, data in files.items():
        assert (root / path).resolve().is_relative_to(root)
        (root / path).write_text(data)
