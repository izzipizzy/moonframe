"""Drive the Rune window_agent example through real pipes and offscreen taps."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
from threading import Timer
import time


def connection(app):
    def request(method, **fields):
        print(json.dumps(dict(method=method, **fields)), file=app.stdin, flush=True)
        line = app.stdout.readline()
        if not line:
            raise RuntimeError(f"Session closed during {method}")
        return json.loads(line)
    return request


def expect(actual, expected):
    if actual != expected:
        raise RuntimeError("Unexpected session reply")


def discover(request):
    description = request("describe")
    if {"method": "actions"} in description["requests"]:
        return request("actions")
    # The headless host lists its authorized owners up front.
    owner, = description["owners"]
    return request("actions", owner=owner)


def select_and_watch(request):
    """Compare public state and effects across sessions, excluding local revisions."""
    catalog = discover(request)
    owner = catalog["owner"]
    # Open the next available row in the currently selected action's group.
    actions = catalog["actions"]
    current, = [item for item in actions if item["selected"]]
    row = next(item for item in actions[actions.index(current) + 1:]
               if item["action"] == current["action"] and item["supported"]
               and not item["disabled"] and not item["ambiguous"])
    target = dict(owner=owner, action=row["action"], id=row["id"])
    before = request("query", **target)
    expect(before["item"]["selected"], False)
    expect(before["revision"], catalog["revision"])
    command = dict(**target, revision=before["revision"])
    expect(request("subscribe", **command), dict(**before, subscribed=True))
    change = request("invoke", **command)
    expect(change["dispatched"], True)
    expect(request("invoke", **command)["error"]["code"], "stale")
    after = request("query", **target)
    expect(change["changes"], [after])
    expect(after["item"]["selected"], True)
    report = request("explain", revision=after["revision"], **target)
    expect(report["observed"]["selected"], True)
    expect(request("unsubscribe", owner=owner), {"unsubscribed": True})
    return catalog["actions"], after["item"], report["declared"], report["unknown"], target


def headless_reference(binary):
    source = Path(__file__).resolve().parents[2] / "crates/moonframe-app/examples/window_agent"
    args = [binary, "--app", source, "--owner", "inbox", "--capture", "--inspect", "--operate"]
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        deadline = Timer(20, proc.kill)
        deadline.start()
        try:
            request = connection(proc)
            # Match the native tap on the draft before picking.
            catalog = discover(request)
            row, = [item for item in catalog["actions"] if item["id"] == "2"]
            draft = dict(owner=catalog["owner"], action=row["action"], id=row["id"])
            token = request("query", **draft)["revision"]
            expect(request("invoke", revision=token, **draft)["dispatched"], True)
            result = select_and_watch(request)
            proc.stdin.close()
            if proc.wait(timeout=5):
                raise RuntimeError("Headless actions failed")
            return result
        finally:
            deadline.cancel()
            if proc.poll() is None:
                proc.kill()


def exchange(app, mode, reference=None):
    request = connection(app)

    permission = {
        "read": "read", "preview": "preview", "reversible": "apply_and_undo",
        "presentation": "apply_undo_and_recover",
    }
    description = request("describe")
    expect({"method": "actions"} in description["requests"], reference is not None)
    expect(description["permission"], permission[mode])
    expect(description.get("presentation", False), mode == "presentation")
    # Only this external test polls. Virtual frames can run faster than real time.
    while True:
        status = request("status")
        if status != {"state": "waiting"}:
            break
        time.sleep(0.01)
    token = status["revision"]
    if not isinstance(token, str) or not token:
        raise RuntimeError("Missing revision")
    expect(status, {
        "state": "ready", "revision": token, "current": True,
        "summary": {
            "version": 1, "inputs": 0, "kind": "module", "props": False,
            "reads": 0, "state": True, "windows": 0,
        },
    })
    def verify(matches, current):
        expect(request("verify", revision=token), {
            "revision": token, "matches": matches, "current": current,
        })

    def step(method, revision, key):
        reply = request(method, revision=revision)
        if "revision" not in reply or reply["revision"] == revision:
            raise RuntimeError(f"{method} failed to advance the session")
        expected = {key: True, "revision": reply["revision"]}
        if key == "previewed":
            if mode == "presentation":
                expected.update(changed_texts=0, changed_styles=1, changed_layout=1)
            else:
                expected["changed_texts"] = 1
        expect(reply, expected)
        return reply["revision"]

    verify(True, True)
    if mode != "read":
        preview = step("preview", token, "previewed")
        verify(True, True)
        if mode == "preview":
            expect(request("apply", revision=preview), {"error": {"code": "denied"}})
        elif mode == "presentation":
            applied = step("apply", preview, "applied")
            if reference is not None:
                expect(select_and_watch(request), reference)
            # A semantic action or a second tap selected another conversation.
            while True:
                reply = request("preview_recovery", revision=applied)
                if reply != {"error": {"code": "stale"}}:
                    break
                time.sleep(0.01)
            restore = reply["revision"]
            expect(reply, {
                "previewed": True, "revision": restore, "changed_texts": 0,
                "changed_layout": 1, "changed_styles": 1,
            })
            expect(request("undo", revision=applied), {"error": {"code": "stale"}})
            step("recover", restore, "recovered")
            verify(False, False)  # The new selection survives.
            if reference is not None:
                selected = request("query", **reference[-1])
                expect(selected["item"], reference[1])
        else:
            applied = step("apply", preview, "applied")
            verify(False, False)
            step("undo", applied, "undone")
            verify(True, False)
            expect(request("undo", revision=applied), {"error": {"code": "stale"}})
    expect(request("release", revision=token), {"released": True})
    expect(request("status"), {"state": "released"})


def run(binary, directory, mode, reference=None):
    script = directory / "pick.json"
    snapshot = directory / "picked.png"
    # Select the draft, start Inspect Element, then pick its row.
    events = [
        dict(t=1, type="tap", x=110, y=182),
        dict(t=2, type="tap", x=705, y=33),
        dict(t=3, type="tap", x=110, y=182),
    ]
    if mode == "presentation" and reference is None:
        events.append(dict(t=12, type="tap", x=110, y=263))
    script.write_text(json.dumps(events))
    command = [
        binary, "--no-user", "--snap", snapshot, "--size", "780x520",
        "--scale", "1", "--script", script, "--at", "20",
    ]
    env = dict(os.environ, XDG_STATE_HOME=str(directory))
    env.pop("MOONFRAME_INBOX_EDIT", None)
    env.pop("MOONFRAME_INBOX_ACTIONS", None)
    if reference is not None:
        env["MOONFRAME_INBOX_ACTIONS"] = "operate,inspect"
    if mode != "read":
        env["MOONFRAME_INBOX_EDIT"] = mode
    with subprocess.Popen(
        command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        env=env,
    ) as app:
        deadline = Timer(30, app.kill)
        deadline.start()
        try:
            exchange(app, mode, reference)
            app.stdin.close()
            if app.wait(timeout=10) or not snapshot.is_file():
                raise RuntimeError("Rune did not finish the snapshot")
        finally:
            deadline.cancel()
            if app.poll() is None:
                app.kill()
    print(f"Verified the {mode} session through private pipes.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="Rune build of the window_agent example")
    parser.add_argument("--mode", choices=["read", "preview", "reversible", "presentation"], default="read")
    parser.add_argument("--compare", type=Path, help="Headless actions example to compare in presentation mode")
    args = parser.parse_args()
    if args.compare and args.mode != "presentation":
        parser.error("--compare requires --mode presentation")
    reference = headless_reference(args.compare.resolve()) if args.compare else None
    with tempfile.TemporaryDirectory() as scratch:
        run(args.binary.resolve(), Path(scratch), args.mode, reference)
