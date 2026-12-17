"""Drive the two test windows with the frozen intent client. One new file per run."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from scripts.explorer.authoring.intent import client


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def undo(ask):
    """Explicit follow-up script. The original submission only supports apply."""
    offer = ask({"method": "describe"})["edit_site"]
    assert offer["mode"] == "undo" and "intents" not in offer
    pick = ask({"method": "picked"})
    target = dict(owner=pick["owner"], action=pick["item"]["action"], id=pick["item"]["id"])
    ack = ask(dict(target, revision=pick["revision"], method=offer["method"]))
    assert ack["proposed"] and ack["revision"] == pick["revision"]
    outcome = ask(dict(method="outcome", proposal=ack["proposal"], revision=ack["revision"]))
    assert outcome["proposal"] == ack["proposal"] and outcome["revision"] == pick["revision"]
    assert outcome["state"] == "loaded" and outcome["draw"] == "observed"
    assert outcome["presentation"] == "unsupported" and "confirmation" not in outcome
    current = ask(dict(target, method="query"))
    assert current["revision"] == outcome["loaded_revision"] != pick["revision"]
    assert current["owner"] == target["owner"]
    assert all(current["item"][k] == target[k] for k in ("action", "id"))
    return dict(verified=True, target=target, revision=current["revision"])


def trial(host, phase, record):
    exchanges = record["exchanges"] = []

    def request(message, probe=False):
        assert len(exchanges) < 12
        print(json.dumps(message), file=host.stdin, flush=True)
        for line in host.stdout:
            if "live-reply " in line:
                reply = json.loads(line.split("live-reply ", 1)[1])
                exchanges.append(dict(request=message, reply=reply, probe=probe))
                return reply
            record.setdefault("log", []).append(line.rstrip())
        raise RuntimeError("test window disconnected")

    def ask(message):
        # The frozen client reads just once. The harness records a separate
        # early probe, then delivers its read after the host completes review.
        if message["method"] == "outcome":
            early = request(message, True)
            assert early["state"] == "queued" and "confirmation" not in early
        return request(message)

    answer = undo(ask) if phase == "Undo" else client.run(ask)
    record["result"] = answer
    print("end", file=host.stdin, flush=True)
    assert answer["verified"] == (phase != "Refuse"), answer
    if phase == "Refuse":
        assert answer["evidence"]["state"] == "denied"
    if phase == "Apply":
        assert answer["evidence"]["draw"] == "observed"
    for line in host.stdout:
        if "live-measure " in line:
            record["host"] = json.loads(line.split("live-measure ", 1)[1])
            assert record["host"]["phase"] == phase
            print(phase, len(exchanges), record["host"])
            return
        record.setdefault("log", []).append(line.rstrip())
    raise RuntimeError("missing host evidence")


def run(renderer, binary, destination):
    prefix = "tests" if renderer == "rune" else "e2e"
    test = prefix + "::command_palette::journey::live::live_review"
    inputs = [
        Path(client.__file__), Path(__file__), ROOT/"crates/moonframe/src/e2e/palette_live.rs",
        ROOT/"crates/moonframe/src/e2e/command_palette/live.rs",
        ROOT/"crates/moonframe-rune/src/tests/command_palette/live.rs",
        ROOT/"app/mods/feedback/main.luau", ROOT/"examples/pipeline/main.luau",
        ROOT/"examples/pipeline/style.luau",
    ]
    inputs += [ROOT/f"examples/pipeline/mods/{name}/main.luau" for name in ("meetings","sidebar","topbar")]
    inputs += [ROOT/f"app/components/{name}.luau" for name in (
        "week-calendar","dropdown","chips","avatar","icon-button","kbd","table","segmented","menu","breadcrumbs")]
    report = dict(renderer=renderer, test=test, executable_sha256=digest(binary),
                  sha256={str(p.relative_to(ROOT)):digest(p) for p in inputs}, trials={})
    start = time.monotonic()
    with destination.open("x") as out, subprocess.Popen(
            [binary, "--ignored", "--exact", test, "--nocapture", "--test-threads=1"],
            cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True) as host:
        try:
            for phase in ("Refuse", "Apply", "Undo"):
                trial(host, phase, report["trials"].setdefault(phase, {}))
            host.stdin.close()
            report["tail"] = host.stdout.read()
            assert host.wait(timeout=10) == 0
        finally:
            if host.poll() is None:
                host.kill()
            report["exit"] = host.wait()
            report["elapsed_ms"] = (time.monotonic()-start)*1000
            print(json.dumps(report, indent=2, ensure_ascii=False), file=out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("renderer", choices=["gpui","rune"])
    parser.add_argument("binary", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    run(args.renderer, args.binary.resolve(), args.destination)
