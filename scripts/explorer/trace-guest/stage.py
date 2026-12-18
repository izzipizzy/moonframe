"""Prepare two instrumented Rune candidates differing in Rust trace emission."""
from pathlib import Path
import hashlib
import runpy
import shutil
import sys

KIT = Path(__file__).resolve().parents[1]
ARRIVAL = KIT / "drain-arrival"


def rewrite(source):
    old = '            trace = log.read().decode(errors="replace")'
    assert source.count(old) == 1
    return source.replace(old, old + '''
            row["stderr"] = trace.replace(state, "<state>").replace(str(Path.cwd()), "<guest>")''')


def stage(dest, binary):
    runpy.run_path(str(ARRIVAL / "stage.py"))["stage"](dest)
    shutil.copyfile(ARRIVAL / "cursor.py", dest / "cursor.py")
    driver = dest / "run_window.py"
    driver.write_text(rewrite(driver.read_text()))
    # Keep the same balanced service and launch order. The original control
    # slot now runs the input-drain candidate with its original logging.
    stream = dest / "stream.py"
    stream.write_text(stream.read_text().replace('("base", "candidate")', '("original", "buffered")'))
    (dest / "rune-base-parallel").unlink()
    (dest / "rune-candidate-parallel").rename(dest / "rune-original-parallel")
    shutil.copy(binary, dest / "rune-buffered-parallel")
    for path in sorted(dest.rglob("*")):
        if path.is_file() and "toolbox" not in path.parts:
            print(hashlib.sha256(path.read_bytes()).hexdigest(), path.relative_to(dest), sep="  ")


if __name__ == "__main__":
    stage(Path(sys.argv[1]), Path(sys.argv[2]))
