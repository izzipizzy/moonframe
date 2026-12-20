"""Move the click 16 points farther into the verified 64-point color strip."""
from pathlib import Path
import gzip
import hashlib
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package import RAW


def lower(original):
    assert original.count("y + 8") == 3
    return original.replace("y + 16 < height", "y + 32 < height").replace("y + 8", "y + 24")


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "reader-hosts"))
    from guest import execute
    work = Path(sys.argv[1])
    raw = Path(sys.argv[2]) if len(sys.argv) > 2 else RAW
    text = json.loads(gzip.decompress((raw/"sources.json.gz").read_bytes()))["payload/marker.swift"]
    digest = hashlib.sha256(lower(text).encode()).hexdigest()
    print(execute(work, f"""
if test -f pilot.jsonl; then mv pilot.jsonl pilot-top.jsonl; fi
sed -i '' 's/y + 8/y + 24/g; s/y + 16 < height/y + 32 < height/g' marker.swift
echo "{digest}  marker.swift" | shasum -a 256 -c -
swiftc -O -parse-as-library marker.swift -o marker
shasum -a 256 marker.swift marker
sed -i '' 's/^.*  marker.swift$/{digest}  marker.swift/' payload.sha256
shasum -a 256 -c payload.sha256
""", 50))
