"""Rerun only failed journeys with the exact original executable, in a separate file."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time

from record import ROOT, sha, test_name

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("record", type=Path)
parser.add_argument("binary", type=Path)
args = parser.parse_args()
header, *runs = (json.loads(line) for line in args.record.read_text().splitlines())
if header["binary"] != sha(args.binary.read_bytes()):
    raise SystemExit("executable changed")
test = test_name(header["renderer"])
with args.record.with_suffix(".retry.jsonl").open("x") as out:
    print(json.dumps(header), file=out, flush=True)
    for run in runs:
        if run["code"] == 0:
            continue
        case = run["case"]
        start = time.monotonic()
        try:
            result = subprocess.run([args.binary.resolve(), "--exact", test, "--ignored",
                                     "--nocapture", "--test-threads=1"],
                                    env=dict(os.environ, MF_REVIEW_SCALE=case), cwd=ROOT,
                                    timeout=50, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            code, output = result.returncode, result.stdout
        except subprocess.TimeoutExpired as exc:
            code, output = 124, exc.stdout or b""
        text = output.decode(errors="replace").replace(str(ROOT), "<repo>")
        text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
        row = dict(case=case, run=run["run"], code=code, output=text, elapsed_s=time.monotonic() - start)
        print(json.dumps(row), file=out, flush=True)
        print(case, code, row["elapsed_s"])
        if code or "1 passed" not in text:
            raise SystemExit("retry failed")
