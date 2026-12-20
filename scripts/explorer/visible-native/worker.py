"""Guest-only synthetic Relay provider. Record allowlisted changes only."""
import json
import os
import sys
import time

state = dict(conversations=[
    dict(id="fake", name="Example", time="9:41", preview="Hi"),
    dict(id="b", name="Bea", time="9:42", preview="Bye"),
    dict(id="jp", name="Kana", time="9:43", preview="仮名"),
], filter="all", selected="fake", search="")
with open(os.environ["RELAY_RECEIPTS"], "x") as out:
    print(json.dumps(state), flush=True)
    for line in sys.stdin:
        msg = json.loads(line)["message"]
        cmd = msg.get("cmd")
        if cmd == "select_chat" and msg["id"] in {"b", "fake", "jp"}:
            state["selected"] = msg["id"]
            event = "select:" + msg["id"]
        elif cmd == "set_search" and msg["query"] in {"", "b", "か", "かな", "仮", "仮名"}:
            state["search"] = msg["query"]
            event = "search:" + msg["query"]
        else:
            event = "unexpected"
        print(json.dumps([time.time_ns() // 1000, event]), file=out, flush=True)
        print(json.dumps(state), flush=True)
