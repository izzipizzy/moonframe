"""Drive one frozen intent client against real, disposable host sessions."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from ..client.run import talk
from . import client

HERE = Path(__file__).resolve().parent
SCENARIOS = ("mapped", "reversed", "redacted", "advanced")


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def record(binary, output):
    result = {"host": digest(binary), "author_files": {
        name: digest(HERE / name) for name in ("client.py", "describe.json", "task.md")
    }, "runs": {}}
    command = [binary, "--ignored", "--exact", "independent::intent_session", "--nocapture"]
    with output.open("x") as stream:
        try:
            for case in SCENARIOS:
                run = result["runs"][case] = {"exchanges": []}
                with subprocess.Popen(command, text=True, stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE) as host:
                    try:
                        print(case, file=host.stdin, flush=True)
                        talk(host, run, client.run)
                        host.stdin.close()
                        run["exit"] = host.wait(timeout=10)
                    finally:
                        if host.poll() is None:
                            host.kill()
                print(case, run["exit"], len(run["exchanges"]), run["evidence"]["verified"])
        finally:
            json.dump(result, stream, ensure_ascii=False, indent=2)
            stream.write("\n")
    if any(run["exit"] for run in result["runs"].values()):
        raise SystemExit("Host rejected at least one trial. See the recording.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    record(args.binary, args.output)
