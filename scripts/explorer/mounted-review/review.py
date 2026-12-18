"""Host-only gate for an exact pair of disposable Cairn test windows."""
import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TARGET = "app/components/command-palette.luau"
OLD = "No matching commands"
NEW = "No commands found"
PROPOSAL = "cairn-empty-1"
PARTS = ("command-palette", "icon-button", "kbd", "key-hints", "nav-buttons",
         "status-bar", "tabs", "title-bar")
INPUTS = ["examples/cairn/" + path for path in
          ("main.luau", "style.luau", "mods/palette/main.luau")] + [
              f"app/components/{part}.luau" for part in PARTS]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def request():
    source = (ROOT / TARGET).read_bytes()
    if source.count(json.dumps(OLD).encode()) != 1:
        raise ValueError("Expected one exact label")
    return {
        "proposal": PROPOSAL,
        "scope": "One disposable Cairn palette per GPUI and Rune test window. "
                 "If approved, automatically restore original bytes after a fresh review. "
                 "No commands or sessions will run.",
        "target": TARGET,
        "from": OLD,
        "to": NEW,
        "inputs_sha256": {path: digest((ROOT / path).read_bytes()) for path in INPUTS},
        "candidate_sha256": digest(source.replace(json.dumps(OLD).encode(), json.dumps(NEW).encode())),
        "reply": {"proposal": PROPOSAL, "decision": "approve or refuse"},
    }


def save(path, obj):
    with path.open("x") as output:
        json.dump(obj, output, indent=2)
        output.write("\n")


def unique(pairs):
    obj = dict(pairs)
    if len(pairs) != len(obj):
        raise ValueError("Duplicate field")
    return obj


def load(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 8192:
        raise ValueError(f"Missing or invalid {path.name}")
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def decide(directory, root, renderer, phase, revision):
    # The relay directory belongs to the host. No guest or application code
    # may write here. The relay is trusted to transcribe the person's answer.
    req = directory / "live-request.json"
    reply = directory / "live-decision.json"
    expected = request()
    if load(req) != expected:
        raise ValueError("Stale request")
    decision = load(reply)
    if reply.stat().st_mtime_ns < req.stat().st_mtime_ns or decision not in [
        {"proposal": PROPOSAL, "decision": choice} for choice in ("approve", "refuse")
    ]:
        raise ValueError("Wrong or stale decision")
    if renderer not in ("gpui", "rune") or phase not in ("apply", "restore") or not revision:
        raise ValueError("Bad host review")
    for path, sha in expected["inputs_sha256"].items():
        local = root / path.removeprefix("app/").removeprefix("examples/cairn/")
        if path == TARGET and phase == "restore":
            sha = expected["candidate_sha256"]
        if local.is_symlink() or digest(local.read_bytes()) != sha:
            raise ValueError(f"Unexpected bytes in {path}")
    receipt = {"proposal": PROPOSAL, "decision": decision["decision"], "renderer": renderer,
               "request_sha256": digest(req.read_bytes()), "revision": revision, "phase": phase}
    if phase == "restore":
        first = load(directory / f"live-{renderer}-apply.json")
        if (decision["decision"] != "approve" or first["revision"] == revision or
                first != {**receipt, "phase": "apply", "revision": first["revision"]}):
            raise ValueError("No matching approval or no fresh pick")
    save(directory / f"live-{renderer}-{phase}.json", receipt)
    return decision["decision"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="command", required=True)
    for name in ("request", "decide"):
        cmd = subs.add_parser(name)
        cmd.add_argument("directory", type=Path)
        if name == "decide":
            cmd.add_argument("root", type=Path)
            cmd.add_argument("renderer")
            cmd.add_argument("phase")
            cmd.add_argument("revision")
    args = parser.parse_args()
    if args.command == "request":
        save(args.directory / "live-request.json", request())
    else:
        print(decide(args.directory, args.root, args.renderer, args.phase, args.revision))


if __name__ == "__main__":
    main()
