"""Give a frozen client two private sessions. Save the wire even on failure."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def talk(host, session, run):
    def ask(message):
        if len(session["exchanges"]) >= 12:
            raise ValueError("too many requests")
        print(json.dumps(message), file=host.stdin, flush=True)
        for line in host.stdout:
            if "reply " in line:
                result = json.loads(line.split("reply ", 1)[1])
                session["exchanges"].append({"request": message, "reply": result})
                return result
        raise ValueError("host disconnected")

    session["evidence"] = run(ask)
    print("end", file=host.stdin, flush=True)


def main():
    import client

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="the compiled palette_review test executable")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    record = {"host_sha256": hashlib.sha256(args.binary.read_bytes()).hexdigest(),
              "client_sha256": hashlib.sha256(Path(client.__file__).read_bytes()).hexdigest(),
              "sessions": []}
    command = [args.binary, "--ignored", "--exact", "independent::private_session", "--nocapture"]
    with args.output.open("x") as output, subprocess.Popen(
        command, stdout=subprocess.PIPE, stdin=subprocess.PIPE, text=True
    ) as host:
        try:
            for phase in ("apply", "undo"):
                session = {"phase": phase, "exchanges": []}
                record["sessions"].append(session)
                talk(host, session, client.run)
            host.stdin.close()
            record["host_result"] = host.wait(timeout=10)
        finally:
            if host.poll() is None:
                host.kill()
            json.dump(record, output, ensure_ascii=False, indent=2)
            output.write("\n")
    if record["host_result"]:
        raise SystemExit("host rejected the interaction")
    print("Host verified the applied label, retained state and exact undo.")


if __name__ == "__main__":
    main()
