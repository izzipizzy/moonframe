"""Measure warm Studio reads, including SQLite lookup and provider serialization."""

import json
import statistics
import tempfile
import time
from contextlib import closing
from pathlib import Path

from data import Registry


def measure(registry, name):
    payload = registry.fetch([name])
    assert len(payload["results"][name]["rows"]) == 200
    durations = []
    for _ in range(250):
        start = time.perf_counter_ns()
        json.dumps(registry.fetch([name]))
        durations.append((time.perf_counter_ns() - start) / 1_000_000)
    print(f"{name} median {statistics.median(durations):.3f} ms, p95 {sorted(durations)[237]:.3f} ms")


def run(root):
    path = root / "sources.json"
    feed = root / "feed.json"
    feed.write_text(json.dumps([{"id": str(i), "value": i} for i in range(200)]))
    sources = {"items": {"kind": "json", "title": "Items", "path": str(feed),
                         "fields": {"id": "text", "value": "number"}, "identity": ["id"]}}
    path.write_text(json.dumps(sources))
    with closing(Registry(path, root / "state.sqlite")) as registry:
        measure(registry, "items")
        if hasattr(registry, "active"):
            sources["totals"] = {"kind": "derived", "from": "items", "title": "Totals",
                                 "select": {"double": {"add": ["items.value", "items.value"]}}}
            path.write_text(json.dumps(sources))
            measure(registry, "totals")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        run(Path(temp))
