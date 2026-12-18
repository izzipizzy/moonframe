"""Two untimed semantic refusals in throwaway fixture copies, with the measured executable."""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from record import RAW, sha
from inject import FIXTURE

CASES = [
    ("stuck-selection", "selected = state.selected,", 'selected = "1",',
     "assertion `left == right` failed"),
    ("unknown-key", "height = 64,", "misspelled_width = true, height = 64,",
     "first.base_problems.is_empty()"),
]


def verify(header, inputs, rows):
    for row, (case, old, new, reason) in zip(rows, CASES, strict=True):
        assert row["case"] == case and row["code"] != 0 and row["binary"] == header["binary"]
        assert row["source"] == sha(inputs[FIXTURE].replace(old, new).encode())
        assert reason in row["output"] and "verified " not in row["output"]
        if case == "stuck-selection":
            assert 'left: ["1"]' in row["output"] and 'right: ["2"]' in row["output"]


if __name__ == "__main__":
    from report import load
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--directory", type=Path, default=RAW)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    header, files, _, _ = load(args.directory)
    runner = args.work / "reader_pairs"
    assert sha(runner.read_bytes()) == header["binary"]
    data = []
    with (args.directory / "refusals.jsonl").open("x") as out:
        for label, before, after, _ in CASES:
            with tempfile.TemporaryDirectory() as tmp:
                directory = Path(tmp) / "fixture"
                shutil.copytree(args.work / "project/fixture", directory)
                path = directory / "main.luau"
                text = path.read_text()
                assert text == files[FIXTURE] and text.count(before) == 1
                path.write_text(text.replace(before, after))
                result = subprocess.run([runner, directory, "AB", "7"], capture_output=True, timeout=5)
                log = (result.stdout + result.stderr).decode().replace(tmp, "<fixture>")
                log = re.sub(r"thread 'main' \(\d+\)", "thread 'main'", log)
                data.append(dict(case=label, source=sha(path.read_bytes()), binary=header["binary"],
                                 code=result.returncode, output=log))
                print(json.dumps(data[-1]), file=out, flush=True)
                print(label, result.returncode)
    verify(header, files, data)
