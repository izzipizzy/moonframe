"""Record only the known synthetic controls and test words in the guest."""

import json
import os
import sys
import time

WORDS = {"", "a", "aé", "k", "ka", "kan", "kanj", "kanji", "か", "かn", "かん", "かんj", "かんじ", "漢字", "感じ", "漢字a", "感じa", "a漢字", "a感じ"}

with open(os.environ["NATIVE_EVENTS"], "x") as output:
    for line in sys.stdin:
        value = json.loads(line)["message"]
        if isinstance(value, dict):
            key = "edit" if "edit" in value else "submit"
            text = value.get(key)
            value = {key: text if text in WORDS else "other"}
        elif value not in ("allowed", "blocked"):
            value = "other"
        print(json.dumps([time.time_ns() // 1000, value]), file=output, flush=True)
