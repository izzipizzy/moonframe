"""Private guest driver, layered over the unchanged frame-delivery stage."""
from pathlib import Path
import subprocess
import sys

CELLS = ("rune-trace", "gpui-trace", "rune-control", "gpui-control", "rune-skip", "rune-fallback")


def order(block):
    if block == -1:
        return [CELLS[i] for i in (0, 1, 4, 5)]
    return [CELLS[(block + i) % len(CELLS)] for i in (0, 1, -1, 2, -2, 3)]


def stage():
    from frames import replace
    driver = replace(Path("trial.py").read_text(),
        ("trial(block, arm, delay_ms, hook)", "trial(block, arm, delay_ms, mode)"),
        ("    row = dict(hook=hook,", "    hook = True\n    row = dict(mode=mode, hook=hook,"),
        ('        if arm == "defer":', '''        if mode != "control":
            env["MF_ROUTE"] = mode
            env["DYLD_INSERT_LIBRARIES"] += ":" + str(Path("Route.dylib").resolve())
        if arm == "defer":'''),
        ('            print(json.dumps(row,', '''            row["route"] = [[kind, int(t), int(a), int(b)] for kind, t, a, b in
                            re.findall(r"route (\\w+) (\\d+) (\\d+) (-?\\d+)", trace)]
            print(json.dumps(row,'''))
    with Path("routed.py").open("x") as f:
        f.write(driver)


if __name__ == "__main__":
    if sys.argv[1:] == ["stage"]:
        stage()
    else:
        if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
            raise SystemExit("Dedicated guest required")
        from routed import trial
        for block in map(int, sys.argv[1:]):
            for label in order(block):
                host, mode = label.split("-")
                trial(block, host + "-parallel", 0, mode)
