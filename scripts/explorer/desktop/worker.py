"""A real process provider. The driver controls when its first request finishes."""

import json
import os
import signal
from pathlib import Path
import sys

root = Path(os.environ["DESKTOP_GATE"])
print('{"phase":"ready"}', flush=True)
for line in sys.stdin:
    message = json.loads(line)["message"]
    if message == "work":
        (root / "waiting").write_text(str(os.getpid()))
        signal.alarm(45)
        with (root / "pipe").open() as gate:
            if gate.read() != "go":
                raise ValueError("bad gate")
        signal.alarm(0)
        print('{"phase":"complete"}', flush=True)
    elif message == "ack":
        (root / "received").touch()
    elif message in ["ascii", "accent", "other", "forbidden"]:
        with (root / "events").open("a") as log:
            print(message, file=log)
