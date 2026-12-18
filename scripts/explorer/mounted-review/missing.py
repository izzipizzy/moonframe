"""Exercise missing decisions in a fresh disposable directory, without a reply."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import review


def main(renderer, binary, destination):
    with tempfile.TemporaryDirectory() as scratch:
        directory = Path(scratch)
        review.save(directory / "live-request.json", review.request())
        result = subprocess.run([sys.executable, "-B", Path(__file__).with_name("record.py"),
                                 renderer, binary, destination, "--relay", directory], check=False)
        data = json.loads(Path(destination).read_bytes())
        if not (result.returncode and data["returncode"] and not data["relay"]
                and "Missing or invalid live-decision.json" in data["output"]
                and "mounted_review {" not in data["output"]
                and "mounted_draw {" not in data["output"]):
            raise SystemExit("Missing decision did not stop the test at the gate")
        print("Expected failure before publication, no approval consumed.")


if __name__ == "__main__":
    main(*sys.argv[1:])
