"""Score drawn controls, public actions and queued messages across six independent owners."""

import json
from pathlib import Path
import subprocess

from .trial import ROOT

RUNNER = ROOT / "target/debug/examples/owner_trials"
TARGETS = {
    "settings": ("setting.toggle", "sync"),
    "grid": ("grid.sort", "size"),
    "search": ("search.cancel", "find"),
    "dialog": ("dialog.dismiss", "rename"),
    "tree": ("tree.open", "detail"),
    "editor": ("document.save", "doc"),
}


def cases(task):
    action, identifier = TARGETS[task]
    queued = {"action": action, "id": identifier}
    def change(text):
        return {"change": True, "value": text}

    submit, passed, failed = {"submit": True}, {"done": True}, {"done": False}
    fold = {"fold": "root"}
    journeys = {
        "settings": [[{"policy": True}, "stale", "disabled", queued, {"policy": False}, "invoke"]],
        "grid": [["disabled", {"check": "two"}, {"sort": "size"}, queued, {"sort": "other"},
                  {"sort": "name"}, {"regroup": True}, {"sort": "name"}]],
        "search": [[change("a"), {"reply": "early", "generation": 1}, "invoke",
                    {"reply": "late", "generation": 1}, change("b"),
                    {"reply": "new", "generation": 3}, change("c"),
                    {"reply": "ignored", "generation": 3}, "invoke", "invoke",
                    {"reply": "closed", "generation": 5}, queued, "disabled"]],
        "dialog": [[passed, submit, "stale", "disabled", queued, failed, "invoke", queued, submit],
                   [submit, queued, passed, passed, queued]],
        "tree": [[{"select": "right"}, fold, "disabled", {"select": "left"}, {"reverse": True},
                  queued, fold, {"select": "missing"}, "invoke", {"select": "root"}, "disabled", queued]],
        "editor": [["disabled", change("first"), "invoke", change("base"), "disabled", queued,
                    change("second"), passed, "invoke", failed, "invoke", passed, failed, "disabled"]],
    }
    return [{"action": action, "id": identifier, "steps": steps} for steps in journeys[task]]


def require(ok, why):
    if not ok:
        raise ValueError(why)


def verify(task, declared, case, request, draws):
    target = {k: request[k] for k in ("action", "id")}
    require(len(draws) == 1 + len(request["steps"]), "missing draw")

    def state(index, **expected):
        observed = draws[index]["state"]
        require(expected.items() <= observed.items(), f"state at step {index} should include {expected}")

    def shows(index, **expected):
        return any(expected.items() <= node.items() for node in draws[index]["draw"])

    def button(index, disabled, reason="unavailable"):
        expected = (reason if disabled else "available") if declared else None
        require(shows(index, disabled=disabled, reason=expected), f"button at step {index}")

    if task == "settings":
        button(0, False)
        button(1, True)
        require(shows(1, text="Managed by organization") and not shows(5, text="Managed by organization"),
                "managed setting reason")
        require(shows(0, key="enter", msg=target), "toggle shortcut")
        state(4, writes=0, enabled=False, managed=True)
        state(6, writes=1, enabled=True, managed=False)
    elif task == "grid":
        button(0, True)
        require(shows(0, click={"sort": "name"}) and not shows(0, click={"sort": "size"}), "headers")
        for i in range(2, 6):
            state(i, sort="name", descending=False, checked={"two": True})
        state(7, descending=True, reversed=True, checked={"two": True})
        order = [n["click"]["check"] for n in draws[7]["draw"] if "check" in n.get("click", {})]
        require(order == ["two", "one"], "regrouped check targets")
        state(8, descending=False, checked={"two": True})
    elif task == "search":
        state(2, result="early")
        for i in (3, 4):
            state(i, open=True, query="", generation=2, dismissals=0, result="")
            require(shows(i, field="find", focus=True, value="", escape=target), "focus and cancel")
        state(6, result="new")
        state(7, result="")
        state(8, result="")
        state(-1, open=False, result="", dismissals=1)
        require(not shows(-1, field="find"), "closed search still drawn")
        button(-1, True)
    elif task == "dialog":
        require(shows(0, backdrop=target, escape=target) and shows(0, click=target), "dismiss routes")
        busy = 5 if case == 0 else 2
        button(busy, True)
        state(busy, open=True, busy=True, dismissals=0)
        for node in draws[busy]["draw"]:
            for field in ("click", "escape", "backdrop"):
                require(node.get(field) in (None, target), f"unexpected busy {field} route")
        if case == 0:
            state(6, open=True, busy=False, dismissals=0)
            button(6, False)
        state(-1, open=False, busy=False, dismissals=1, restored=True)
        require(shows(-1, field="launcher", focus=True), "launcher did not request focus")
    elif task == "tree":
        button(2, True)
        state(6, selected="right", expanded=False, reversed=True, opens=0)
        require(not shows(6, text="Readme"), "folded leaf still drawn")
        order = [n["click"]["select"] for n in draws[7]["draw"] if "select" in n.get("click", {})]
        require(order == ["root", "right", "left"], "reversed leaves")
        state(9, selected="right", opens=1, opened="right")
        state(-1, selected="root", opens=1)
    elif task == "editor":
        button(0, True, "clean")
        require(shows(2, key="s", msg=target), "save shortcut")
        button(4, True, "saving")
        state(6, pending="first", text="base", writes=1, dirty=False)
        state(8, text="second", saved="first", dirty=True)
        state(10, text="second", saved="first", dirty=True, writes=2)
        button(10, False)
        state(-1, text="second", saved="second", dirty=False, writes=3)
        button(-1, True, "clean")


def run(task, path: Path, declared):
    results = []
    for index, request in enumerate(cases(task)):
        proc = subprocess.run([RUNNER, path], input=json.dumps(request), capture_output=True,
                              text=True, timeout=20)
        result = {"request": request, "passed": False}
        if proc.returncode:
            result["failure"] = proc.stderr.strip()
        else:
            result.update(json.loads(proc.stdout))
            try:
                verify(task, declared, index, request, result["draws"])
                result["passed"] = True
            except ValueError as error:
                result["failure"] = str(error)
        results.append(result)
    return results
