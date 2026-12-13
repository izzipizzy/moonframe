"""Named read-only sources for Moonframe. Messages select names, never paths or SQL."""

import csv
import io
import json
import math
import sqlite3
import sys
import time
from contextlib import closing
from http.client import HTTPException
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, build_opener

ROOT = Path(__file__).resolve().parent
MAX_BYTES = 1_048_576
MAX_ROWS = 200
MAX_FIELDS = 8
MAX_SOURCES = 4


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def bounded(stream):
    raw = stream.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError("Source exceeds 1 MiB")
    return raw.decode("utf-8-sig")


def records(spec):
    kind = spec["kind"]
    if kind == "https":
        url = spec["url"]
        parts = urlsplit(url)
        if parts.scheme != "https" or not parts.hostname or parts.username is not None:
            raise ValueError("Expected a public HTTPS URL without credentials")
        with build_opener(NoRedirect).open(url, timeout=8) as response:
            body = bounded(response)
    else:
        path = (ROOT / Path(spec["path"]).expanduser()).resolve()
        if kind == "sqlite":
            # Table and projected columns come only from the host's registry.
            def quote(name):
                return '"' + name.replace('"', '""') + '"'

            table = quote(spec["table"])
            with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
                if hasattr(db, "setlimit"):
                    db.setlimit(sqlite3.SQLITE_LIMIT_LENGTH, MAX_BYTES)
                db.execute("PRAGMA trusted_schema = OFF")
                db.execute("PRAGMA query_only = ON")
                deadline = time.monotonic() + 2
                db.set_progress_handler(lambda: time.monotonic() > deadline, 10000)
                # Qualifying columns makes SQLite reject unknown names even with DQS.
                columns = ", ".join("src." + quote(name) for name in spec["fields"])
                for row in db.execute(f"SELECT {columns} FROM {table} AS src LIMIT ?", (MAX_ROWS + 1,)):
                    yield dict(zip(spec["fields"], row))
            return
        if not path.is_file():
            raise ValueError("Expected a regular data file")
        with path.open("rb") as stream:
            body = bounded(stream)
        if kind == "csv":
            reader = csv.DictReader(io.StringIO(body, newline=""), strict=True)
            names = reader.fieldnames or []
            if len(names) != len(set(names)) or not set(spec["fields"]).issubset(names):
                raise ValueError("Missing or duplicate CSV columns")
            for row in reader:
                if None in row or None in row.values():
                    raise ValueError(f"Wrong number of columns at CSV line {reader.line_num}")
                yield row
            return
        if kind != "json":
            raise ValueError("Unknown source kind")

    rows = json.loads(body)
    if "key" in spec:
        rows = rows[spec["key"]]
    if not isinstance(rows, list):
        raise ValueError("Expected a JSON array of records")
    yield from rows


def project(spec):
    rows = []
    for index, record in enumerate(records(spec)):
        if index == MAX_ROWS:
            raise ValueError(f"More than {MAX_ROWS} rows. Narrow the source or use a SQLite view.")
        if not isinstance(record, dict):
            raise ValueError(f"Row {index + 1} must be an object")
        row = {}
        for name, kind in spec["fields"].items():
            if name not in record:
                raise ValueError(f"Missing column {name}")
            value = record[name]
            if value is None:
                continue
            if kind == "number":
                try:
                    value = float(value)
                    if not math.isfinite(value):
                        raise ValueError
                except (ValueError, TypeError, OverflowError):
                    raise ValueError(f"Expected a number for {name} in row {index + 1}") from None
            elif isinstance(value, (str, int, float, bool)):
                value = str(value)
                if len(value) > 512:
                    raise ValueError(f"Text too long in {name} in row {index + 1}")
            else:
                raise ValueError(f"Expected scalar values for {name}")
            row[name] = value
        rows.append(row)
    if len(json.dumps(rows)) > 160_000:
        raise ValueError("Result too large. Select fewer columns.")
    return rows


def catalog(path):
    sources = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(sources, dict) or len(sources) > 32:
        raise ValueError("Expected a map of at most 32 sources")
    for name, spec in sources.items():
        if name in ("repo", "mine") or not name.isidentifier() or not isinstance(spec, dict):
            raise ValueError("Expected a named source definition")
        fields = spec.get("fields")
        if not isinstance(fields, dict) or not 1 <= len(fields) <= MAX_FIELDS:
            raise ValueError(f"{name} needs 1 to {MAX_FIELDS} fields")
        if not all(key and value in ("number", "text") for key, value in fields.items()):
            raise ValueError(f"Invalid fields in {name}")
        if spec.get("kind") not in ("csv", "sqlite", "json", "https") or not isinstance(spec.get("title"), str):
            raise ValueError(f"Invalid kind or title in {name}")
    return sources


class Registry:
    def __init__(self, path):
        self.path = path
        self.cache = {}
        self.sources = {}

    def fetch(self, names, refresh=False):
        try:
            definitions = catalog(self.path)
        except (OSError, ValueError, RecursionError) as error:
            return {"error": str(error), "catalog": {}, "results": {}}
        self.cache = {k: v for k, v in self.cache.items() if k in definitions and definitions[k] == self.sources[k]}
        self.sources = definitions
        public = {k: {field: v[field] for field in ("title", "kind", "fields")} for k, v in definitions.items()}
        results = {}
        for name in dict.fromkeys(names):
            if name not in definitions:
                results[name] = {"error": "Source isn't registered"}
                continue
            cached = self.cache.get(name)
            if not refresh and cached and time.monotonic() - cached[0] < 60:
                results[name] = cached[1]
                continue
            try:
                result = {"rows": project(definitions[name]), "updated": time.strftime("%H:%M:%S")}
                self.cache[name] = (time.monotonic(), result)
                results[name] = result
            except (OSError, HTTPException, sqlite3.Error, ValueError, TypeError, KeyError, csv.Error, RecursionError) as error:
                # Keep the warning until a successful read, even on a quick tab switch.
                stale = {**(cached[1] if cached else {}), "error": str(error)}
                self.cache[name] = (float("-inf"), stale)
                results[name] = stale
        return {"catalog": public, "results": results}


def serve(registry):
    print(json.dumps(registry.fetch([])), flush=True)
    for line in sys.stdin:
        request = json.loads(line)
        message = request.get("message")
        if request.get("from") != "studio" or not isinstance(message, dict):
            continue
        names = message.get("sources")
        if not isinstance(names, list) or len(names) > MAX_SOURCES or not all(isinstance(n, str) for n in names):
            continue
        print(json.dumps(registry.fetch(names, message.get("refresh") is True)), flush=True)


if __name__ == "__main__":
    registry = Registry(ROOT / "sources.json")
    if len(sys.argv) == 1:
        serve(registry)
    elif sys.argv[1:] == ["list"]:
        print(json.dumps(registry.fetch([]), indent=2))
    elif len(sys.argv) == 3 and sys.argv[1] == "query":
        print(json.dumps(registry.fetch([sys.argv[2]]), indent=2))
    else:
        sys.exit("Usage: data.py [list | query NAME]")
