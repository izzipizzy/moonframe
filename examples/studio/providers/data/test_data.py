"""Exercise file adapters, registry caching and the actual process protocol."""

import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

from data import ROOT, Registry
from moondata.provider import MAX_ROWS, project


class Sources(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.file = self.root / "input"
        self.spec = {
            "title": "Stats",
            "kind": "csv",
            "path": str(self.file),
            "fields": {"name": "text", "total": "number"},
        }
        self.path = self.root / "sources.json"
        self.path.write_text(json.dumps({"stats": self.spec}))
        self.registry = Registry(self.path)
        self.addCleanup(self.registry.close)

    def test_csv_projection_and_quotes(self):
        self.file.write_text('name,total,private\n"one,two",2.5,hidden\n')
        self.assertEqual(project(self.spec), [{"name": "one,two", "total": 2.5}])

    def test_bad_csv_shape(self):
        for body in ["name,total,total\n", "name,total\na\n", "name,total\na,4,x\n", "unknown\n"]:
            self.file.write_text(body)
            with self.assertRaises(ValueError):
                project(self.spec)

    def test_json_nested_array_and_null(self):
        self.file.write_text('{"data":[{"name":"a","total":null}]}')
        self.assertEqual(project(dict(self.spec, kind="json", key="data")), [{"name": "a"}])

    def test_sqlite_view_and_quoted_names(self):
        with closing(sqlite3.connect(self.file)) as db:
            db.execute("""CREATE VIEW "group" AS SELECT 'a' AS name, 9 AS total, 8 AS hidden""")
        spec = dict(self.spec, kind="sqlite", table="group")
        self.assertEqual(project(spec), [{"name": "a", "total": 9}])
        with self.assertRaises(sqlite3.OperationalError):
            project(dict(spec, fields={"missing": "number"}))
        missing = self.root / "missing.db"
        with self.assertRaises(sqlite3.OperationalError):
            project(dict(spec, path=str(missing)))
        self.assertFalse(missing.exists())

    def test_reject_invalid_numbers_or_excess_rows_instead_of_undercounting(self):
        for body in ["a,nan\n", "a,infinity\n", "a,b\n", "a,3\n" * (MAX_ROWS + 1)]:
            self.file.write_text("name,total\n" + body)
            with self.assertRaises(ValueError):
                project(self.spec)

    def test_catalog_never_fetches_or_publishes_paths(self):
        payload = self.registry.fetch([])
        self.assertEqual(payload["results"], {})
        self.assertNotIn("path", payload["catalog"]["stats"])
        self.assertIn("error", self.registry.fetch(["unknown"])["results"]["unknown"])

    def test_refresh_cache_and_stale_on_failure(self):
        self.file.write_text("name,total\na,2\n")
        first = self.registry.fetch(["stats", "stats"])["results"]["stats"]
        self.file.write_text("name,total\na,4\n")
        self.assertEqual(self.registry.fetch(["stats"])["results"]["stats"], first)
        fresh = self.registry.fetch(["stats"], refresh=True)["results"]["stats"]
        self.assertEqual(fresh["rows"][0]["total"], 4)
        self.file.unlink()
        stale = self.registry.fetch(["stats"], refresh=True)["results"]["stats"]
        self.assertIn("error", stale)
        self.assertEqual(stale["rows"], fresh["rows"])
        self.assertIn("error", self.registry.fetch(["stats"])["results"]["stats"])
        self.path.write_text(json.dumps({"stats": dict(self.spec, path="missing.csv")}))
        self.assertNotIn("rows", self.registry.fetch(["stats"])["results"]["stats"])

    def test_malformed_registry_recovers(self):
        self.path.write_text("bad")
        self.assertIn("error", self.registry.fetch([]))
        self.path.write_text("{}")
        self.assertNotIn("error", self.registry.fetch([]))

    def test_https_only(self):
        for url in ["file:///tmp/data", "http://example.org", "https://user@example.org"]:
            with self.assertRaises(ValueError):
                project(dict(self.spec, kind="https", url=url))

    def test_windows_receive_separate_boards_and_traces(self):
        messages = [
            {"window": "a", "sources": ["comparison"]},
            {"window": "b", "sources": ["listings"]},
            {"window": "a", "trace": {"source": "comparison", "row": 1}},
            {"window": "b", "trace": {"source": "listings", "row": 2}},
        ]
        output = subprocess.run(
            [sys.executable, "-B", str(ROOT / "data.py")],
            input="".join(json.dumps({"from": "studio", "message": m}) + "\n" for m in messages),
            env=dict(os.environ, XDG_STATE_HOME=str(self.root)),
            text=True, capture_output=True, check=True, timeout=8,
        )
        views = {v["window"]: v for v in map(json.loads, output.stdout.splitlines()) if "window" in v}
        for window, name, row in [("a", "comparison", 1), ("b", "listings", 2)]:
            view = views[window]
            self.assertEqual(set(view["results"]), {name})
            self.assertTrue(view["results"][name]["rows"])
            first = view["trace"]["steps"][0]
            self.assertEqual((first["source"], first["row"]), (name, row))

    def test_other_window_does_not_refresh_or_clear_selection(self):
        self.file.write_text("name,total\nA,15\n")
        self.spec["ttl"] = 0
        self.path.write_text(json.dumps({"stats": self.spec, "other": self.spec}))
        self.registry.fetch(["stats"])
        self.assertEqual(set(self.registry.request(["other"], True, "b")), {"other"})
        self.registry.request([], window="b")
        self.assertEqual(self.registry.snapshot()["results"]["stats"]["rows"][0]["total"], 15)

    def test_provider_process_authorizes_sender_and_publishes_once(self):
        messages = [
            {"from": "other", "message": {"sources": ["usage"]}},
            {"from": "studio", "message": {"sources": ["usage", "usage"], "path": "ignored"}},
        ]
        output = subprocess.run(
            [sys.executable, "-B", str(ROOT / "data.py")],
            input="".join(json.dumps(msg) + "\n" for msg in messages),
            env=dict(os.environ, XDG_STATE_HOME=str(self.root)),
            text=True, capture_output=True, check=True, timeout=5,
        )
        catalog, snapshot = map(json.loads, output.stdout.splitlines())
        self.assertIn("usage", catalog["catalog"])
        self.assertEqual(snapshot["results"]["usage"]["rows"], project(dict(json.loads((ROOT / "sources.json").read_text())["usage"], path=str(ROOT / "usage.csv"))))


if __name__ == "__main__":
    unittest.main()
