"""Private VM stage combining the pacing and drawable probes on the same click."""
from pathlib import Path
import subprocess
import sys

CELLS = ("rune-trace-short", "rune-gate-short", "rune-skip-short",
         "rune-trace-long", "rune-gate-long", "gpui-trace-short")
HOLDS = {"short": 12000, "long": 55000}
SETTLE_MS = 250


def order(block):
    if block == -1:
        return [CELLS[i] for i in (0, 1, 3, 5)]
    return [CELLS[(block + step) % len(CELLS)] for step in (0, 1, -1, 2, -2, 3)]


def stage():
    from frames import replace
    # Share the last tagged Metal commit with the display-link probe, in this process only.
    stripe = replace(Path("Submit.m").read_text(),
        ("    logTime(\"commit\", n, before, entry, clockUs());", """    atomic_store(&latest, before);
    logTime("commit", n, before, entry, clockUs());"""))
    pacing = replace(Path("Pacing.m").read_text(),
        ('once = !strcmp(mode, "once");', 'once = !strcmp(mode, "gate");'),
        ("    if (hit && once && t < atomic_exchange(&onceUntil, 0)) {", """    Stamp previous = atomic_load(&latest);
    Stamp age = t - previous;
    BOOL stopped = atomic_load(&resting);
    if (hit && active()) mark("attempt", t, previous, stopped);
    if (hit && once && t < atomic_exchange(&onceUntil, 0)
        && stopped && previous && age >= 0 && age < 25000) {"""),
        ("    if (hit) mark(\"start\"", """    if (hit && !status) atomic_store(&resting, false);
    if (hit) mark("start" """.rstrip()),
        ("    if (hit) mark(\"stop\"", """    if (hit && !status) atomic_store(&resting, true);
    if (hit) mark("stop" """.rstrip()))
    common = "#include <stdatomic.h>\nstatic atomic_llong latest;\nstatic atomic_bool resting;\n"
    observer = replace(Path("strip.swift").read_text(),
        ("    var serial = 0", """    let dwell = UInt32(ProcessInfo.processInfo.environment["MF_DWELL"] ?? "") ?? 0
    var serial = 0"""),
        ("        trace.afterDown = Int(CACurrentMediaTime() * 1e6)", """        trace.afterDown = Int(CACurrentMediaTime() * 1e6)
        guard dwell > 0, dwell < 100000 else { exit(7) }
        usleep(dwell)"""))
    driver = replace(Path("capture.py").read_text(),
        ("trial(block, arm, delay_ms, stripe)", "trial(block, arm, delay_ms, mode, dwell)"),
        ("    row = dict(stripe=stripe,", "    stripe = True\n    row = dict(mode=mode, dwell=dwell, stripe=stripe,"),
        ('            env["MF_FIXTURE_STRIPE"]', '            env["MF_ROUTE"] = mode\n            env["MF_FIXTURE_STRIPE"]'),
        ('Path("Submit.dylib")', 'Path("Restart.dylib")'),
        ('with child("./pixel")', 'with child("./gesture", env=dict(os.environ, MF_DWELL=str(dwell)))'),
        ('            print(json.dumps(row,', '''            row["route"] = [[kind, int(t), int(a), int(b)] for kind, t, a, b in
                            re.findall(r"route (\\w+) (\\d+) (\\d+) (-?\\d+)", trace)]
            print(json.dumps(row,'''))
    for file, content in (("Restart.m", common + stripe + pacing),
                          ("gesture.swift", observer), ("gesture.py", driver)):
        with Path(file).open("x") as output:
            output.write(content)


if __name__ == "__main__":
    if sys.argv[1:] == ["stage"]:
        stage()
    else:
        if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
            raise SystemExit("Dedicated guest required")
        from gesture import trial
        for block in map(int, sys.argv[1:]):
            for label in order(block):
                host, mode, dwell = label.split("-")
                trial(block, host + "-parallel", SETTLE_MS, mode, HOLDS[dwell])
