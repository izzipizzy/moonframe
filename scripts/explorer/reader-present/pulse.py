"""Eleven changes, then EOF-controlled shutdown. No host inputs."""
import json
import select
import sys

for step in range(1,12):
    if select.select([sys.stdin], [], [], .22 if step > 1 else .85)[0]:
        sys.exit(0)
    print(json.dumps({"step":step}), flush=True)
sys.stdin.read()
