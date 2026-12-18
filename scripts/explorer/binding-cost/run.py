"""Run serial, fresh GPUI processes. Only pilot and main enable the measurement clock."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

base = Path(sys.argv[1]).resolve()
phase = sys.argv[2]
pairs, warm, rounds = {"check": (12, 1, 1), "pilot": (2, 2, 3), "main": (24, 6, 30)}[phase]
binaries = {arm: base / arm / "dense" for arm in ("stock", "revised")}
hashes = {arm: hashlib.sha256(exe.read_bytes()).hexdigest() for arm, exe in binaries.items()}
for pair in range(pairs):
    # Adjacent pairs invert build order. Twelve pairs cover every build and mode order.
    order = ("AB", "BA", "BA", "AB")[pair % 4]
    offset = pair // 2 % 6
    for letter in order:
        arm = {"A": "stock", "B": "revised"}[letter]
        env = dict(os.environ, BIND_ARM=arm, BIND_MEASURE=str(int(phase != "check")),
                   BIND_WARM=str(warm), BIND_ROUNDS=str(rounds), BIND_OFFSET=str(offset))
        result = subprocess.run([binaries[arm], "--exact", "dense", "--nocapture",
                                 "--test-threads=1"], env=env, capture_output=True, text=True,
                                timeout=15)
        print(json.dumps(dict(phase=phase, pair=pair, order=order, offset=offset, arm=arm,
                              warm=warm, rounds=rounds, binary=hashes[arm],
                              status=result.returncode, stdout=result.stdout,
                              stderr=result.stderr), separators=(",", ":")), flush=True)
        assert result.returncode == 0 and "1 passed; 0 failed" in result.stdout, (arm, pair)
