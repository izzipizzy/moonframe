"""Build a trace-only observer from the prior tagged-gesture study."""
from pathlib import Path
import subprocess
import sys

CELLS = ("base-short", "candidate-short", "base-long", "candidate-long")
HOLDS = {"short": 12000, "long": 55000}


def order(block):
    if block < 0:
        return CELLS
    # Four balanced rows then two complementary rows.
    return [CELLS[(block + i) % 4] for i in (0, 1, 3, 2)] if block < 4 else CELLS[::1 if block == 4 else -1]


def stage():
    from frames import replace

    source = Path("Restart.m").read_text()
    # Remove all earlier intervention paths before compiling. Forward every start and tick.
    for start, end in (
        ("    if (hit && once &&", "    CVReturn status = CVDisplayLinkStart(link);"),
        ("    if (atomic_exchange(&skip", "    CVReturn status = original("),
        ("static CVReturn probeCVDisplayLinkCreateWithActiveCGDisplays", "static CVReturn probeCVDisplayLinkStart("),
        ("    if (e.type == NSEventTypeLeftMouseUp && once)", "\n}"),
        ('    fallback = !strcmp(mode, "fallback");', "    enabled = YES;"),
        ("static atomic_bool skip;", "static BOOL fallback, withhold, enabled;"),
    ):
        i = source.index(start)
        source = source[:i] + source[source.index(end, i):]
    source = source.replace("static BOOL fallback, withhold, enabled;", "static BOOL enabled;")
    source = source.replace("    Stamp age = t - previous;\n", "")
    if any(x in source for x in ("onceUntil", "withheld", "declined", "kCVReturnError", "withhold")):
        raise ValueError("intervention left in probe")
    driver = replace(Path("gesture.py").read_text(),
        ('            env["MF_ROUTE"] = mode', '''            env["RUNE_PERF"] = "0"
            env["MF_ROUTE"] = mode'''),
        ('            print(json.dumps(row,', r'''            row["drain"] = [[int(t), kind, int(n)] for t, kind, n in
                            re.findall(r"drain (\d+) (pace|guard|early|press) (\d+)", trace)]
            print(json.dumps(row,'''))
    for name, code in (("Observe.m", source), ("run_window.py", driver)):
        with Path(name).open("x") as out:
            out.write(code)


if __name__ == "__main__":
    if sys.argv[1:] == ["stage"]:
        stage()
    else:
        if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
            raise SystemExit("Dedicated guest required")
        from run_window import trial
        for block in map(int, sys.argv[1:]):
            for condition in order(block):
                arm, length = condition.split("-")
                trial(block, "rune-" + arm + "-parallel", 250, "trace", HOLDS[length])

