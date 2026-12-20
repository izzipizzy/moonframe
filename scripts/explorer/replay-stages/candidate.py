"""Generate a clean, experimental patch independently of timing probes."""
import difflib
from pathlib import Path
from stage import ROOT, HERE, JOB, CAP


def candidate():
    tests = CAP + "/edit/library/tests.rs"
    original = (ROOT / JOB).read_text()
    loop = """self.draws
            .into_iter()
            .map(|draw| draw.run(&library))
            .collect()"""
    assert original.count(loop) == 1
    source = original.replace(loop, "parallel::run(self.draws, &library)")
    source = source.replace("Both isolated VMs start and die on the worker.",
                            "Every isolated VM stays on its creating thread.\nmod parallel;\n")
    previous = (ROOT / tests).read_text()
    return {
        JOB: (original, source),
        JOB[:-3] + "/parallel.rs": ("", (HERE / "parallel.rs").read_text()),
        tests: (previous, previous + "\n" + (HERE / "order.rs").read_text()),
    }


def diff():
    return "".join(line for path, (old, new) in candidate().items()
                   for line in difflib.unified_diff(old.splitlines(True), new.splitlines(True),
                                                   "a/" + path if old else "/dev/null", "b/" + path))


if __name__ == "__main__":
    patch = HERE / "candidate.patch"
    if patch.exists():
        assert patch.read_text() == diff()
    else:
        with patch.open("x") as out:
            out.write(diff())
