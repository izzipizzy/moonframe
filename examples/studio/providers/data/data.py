"""Studio's Moonframe provider entry point and offline commands."""

import json
import sys
from contextlib import closing
from pathlib import Path

ROOT = Path(__file__).resolve().parent
if not (ROOT / "moondata").is_dir() and len(ROOT.parents) >= 4:
    sys.path.insert(0, str(ROOT.parents[3] / "runtimes"))

import moondata
from moondata import host
from moondata.provider import Registry, serve
from moondata.store import database_path


if __name__ == "__main__":
    path = ROOT / "sources.json"
    with closing(Registry(path, database_path(path))) as registry:
        if len(sys.argv) == 1:
            serve(registry, owner="studio")
        elif sys.argv[1:] == ["list"]:
            print(json.dumps(registry.fetch([]), indent=2))
        elif len(sys.argv) == 3 and sys.argv[1] == "login":
            host.browser(host.binding("sessions", sys.argv[2]), login=True)
            print("Sign in, then close the dedicated browser before opening the source.")
        elif len(sys.argv) == 3 and sys.argv[1] == "share":
            name = sys.argv[2]
            registry.request([name])
            result = registry.snapshot().get("results", {}).get(name, {})
            if result.get("error") or "rows" not in result or result.get("updating"):
                sys.exit("Choose a current saved dataset")
            spec = registry.sources[name]
            moondata.publish("studio", name, spec["title"], spec["fields"], result["rows"], spec.get("identity", []))
            print("Published the current snapshot to local Moonframe apps.")
        elif len(sys.argv) == 3 and sys.argv[1] == "unshare":
            moondata.unpublish("studio", sys.argv[2])
        elif len(sys.argv) == 3 and sys.argv[1] == "install":
            registry.request([])
            registry.manage({"install": Path(sys.argv[2]).read_text(encoding="utf-8")})
            if registry.notice.startswith("Could not"):
                sys.exit(registry.notice)
            print(registry.notice)
        elif len(sys.argv) == 3 and sys.argv[1] == "query":
            print(json.dumps(registry.fetch([sys.argv[2]]), indent=2))
        elif len(sys.argv) == 3 and sys.argv[1] == "approved":
            registry.request([sys.argv[2]])
            registry.snapshot()
            if sys.argv[2] not in registry.review_jobs:
                sys.exit("Choose a saved review dataset")
            print(json.dumps(list(registry.reviews.approved(registry.review_jobs[sys.argv[2]][1])), indent=2))
        elif len(sys.argv) == 4 and sys.argv[1] == "trace" and sys.argv[3].isdigit():
            registry.request([sys.argv[2]])
            result = registry.snapshot(inspect={"source": sys.argv[2], "row": int(sys.argv[3])})
            print(json.dumps(result.get("trace", result), indent=2))
        else:
            sys.exit("Usage: data.py [list | query NAME | trace NAME ROW | install FILE | approved NAME | login SESSION | share NAME | unshare NAME]")
