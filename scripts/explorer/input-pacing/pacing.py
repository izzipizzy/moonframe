"""Run only on the isolated guest, with the pinned input-route stage."""
from pathlib import Path
import subprocess
import sys

ARMS = ("rune-trace", "rune-skip", "rune-once", "gpui-trace")
DELAYS = {"early": 0, "idle": 250}
CELLS = [arm + "-" + delay for delay in DELAYS for arm in ARMS]


def order(block):
    if block == -1:
        return [CELLS[i] for i in (0, 2, 5, 7)]
    # Williams design. Each condition visits each slot exactly once.
    return [CELLS[(block + offset) % len(CELLS)] for offset in (0, 1, -1, 2, -2, 3, -3, 4)]


def probe(source):
    """Observe stops and callback periods. Leave the app untouched before the first up."""
    for old, new in (
        ("static atomic_bool skip;", """static atomic_bool skip;
static atomic_llong onceUntil;
static BOOL once;"""),
        ('    withhold = !strcmp(mode, "skip");', '''    withhold = !strcmp(mode, "skip");
    once = !strcmp(mode, "once");'''),
        ("    if (e.type == NSEventTypeLeftMouseUp && withhold)",
         """    if (e.type == NSEventTypeLeftMouseUp && once) {
        Stamp armed = now();
        atomic_store(&onceUntil, armed + 60000);
        mark("armed", armed, 60000, 0);
    }
    if (e.type == NSEventTypeLeftMouseUp && withhold)"""),
        ("    if (atomic_exchange(&skip, false)) {",
         """    mark("period", t, out->videoRefreshPeriod, out->videoTimeScale);
    if (atomic_exchange(&skip, false)) {"""),
        ("    CVReturn status = CVDisplayLinkStart(link);",
         """    if (hit && once && t < atomic_exchange(&onceUntil, 0)) {
        mark("declined", t, now(), kCVReturnError);
        return kCVReturnError;
    }
    CVReturn status = CVDisplayLinkStart(link);"""),
        ("PROBE(CVDisplayLinkStart);", """PROBE(CVDisplayLinkStart);
static CVReturn probeCVDisplayLinkStop(CVDisplayLinkRef link) {
    BOOL hit = HOST();
    Stamp t = now();
    CVReturn status = CVDisplayLinkStop(link);
    if (hit) mark("stop", t, now(), status);
    return status;
}
PROBE(CVDisplayLinkStop);"""),
    ):
        if source.count(old) != 1:
            raise ValueError(old)
        source = source.replace(old, new)
    return source


if __name__ == "__main__":
    if sys.argv[1:] == ["stage"]:
        with Path("Pacing.m").open("x") as out:
            out.write(probe(Path("Match.m").read_text()))
    else:
        if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
            raise SystemExit("Dedicated guest required")
        from routed import trial
        for i in map(int, sys.argv[1:]):
            for label in order(i):
                host, mode, when = label.split("-")
                trial(i, host + "-parallel", DELAYS[when], mode)
