"""Named read-only sources for Moonframe. Board queries select names. Installing a manifest grants no access."""

import csv
import io
import json
import math
import sqlite3
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from http.client import HTTPException
from pathlib import Path
from queue import Queue
from threading import Thread

from . import compose, connectors, discover, host, read, reviews, runtime, transform
from .delivery import Delivery
from .remote import MAX_BYTES, download
from .store import MAX_ROWS, Batch, Store, digest

MAX_FIELDS = 8
MAX_SOURCES = 4


def bounded(stream):
    raw = stream.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError("Source exceeds 1 MiB")
    return raw.decode("utf-8-sig")


def records(spec, checkpoint, batch):
    kind = spec["kind"]
    if kind == "session":
        yield from host.browser(spec["_session"], batch=batch)
        return
    if kind == "shared":
        yield from read(spec)
        return
    if kind == "browser":
        # Parse only the approved response. Never run page scripts or
        # load subresources, follow redirects, or attach bearer credentials.
        html = download(spec, checkpoint, batch)
        if batch.mode != "unchanged":
            yield from connectors.table_rows(html, spec["table"], spec["fields"])
        return
    if kind == "mcp":
        rows = connectors.resource(spec, batch)
    elif kind == "https":
        rows = download(spec, checkpoint, batch, connectors.credentials(spec["url"]))
        if batch.mode == "unchanged":
            return
    else:
        path = Path(spec["path"]).expanduser().resolve()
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
    if "luau" in spec:
        rows = transform(spec["luau"], rows)
    if not isinstance(rows, list):
        raise ValueError("Expected a JSON array of records")
    yield from rows


def project(spec, checkpoint=None, batch=None):
    return normalize(spec["fields"], records(spec, checkpoint or {}, batch or Batch()))


def normalize(fields, records):
    rows = []
    for index, record in enumerate(records):
        if index == MAX_ROWS:
            raise ValueError(f"More than {MAX_ROWS} rows. Narrow the source or use a SQLite view.")
        if not isinstance(record, dict):
            raise ValueError(f"Row {index + 1} must be an object")
        row = {}
        for name, kind in fields.items():
            if name not in record:
                raise ValueError(f"Missing column {name}")
            value = record[name]
            if value is None:
                continue
            if kind == "number":
                if isinstance(value, bool):
                    raise ValueError(f"Expected a number for {name}")
                try:
                    value = float(value)
                    if not math.isfinite(value):
                        raise ValueError
                except (ValueError, TypeError, OverflowError):
                    raise ValueError(f"Expected a number for {name} in row {index + 1}") from None
            elif kind == "boolean":
                if value in (True, "true", "1"):
                    value = True
                elif value in (False, "false", "0"):
                    value = False
                else:
                    raise ValueError(f"Expected a boolean for {name} in row {index + 1}")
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


def catalog(path, packages=None):
    sources = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(sources, dict):
        for spec in sources.values():
            if isinstance(spec, dict):
                if any(k.startswith("_") for k in spec) or "kind" not in spec:
                    raise ValueError("Missing source kind or reserved source settings")
                if "acquire" in spec or spec["kind"] in ("session", "agent", "shared"):
                    raise ValueError("Install shared, session and acquisition sources through Add source")
                if spec.get("kind") in ("csv", "json", "sqlite") and isinstance(spec.get("path"), str):
                    spec["path"] = str(path.parent / Path(spec["path"]).expanduser())
                runtime.bind(spec)
    if packages and isinstance(sources, dict):
        unavailable = packages.load(sources, validate_catalog)
        while unavailable:
            blocked = {name for name, spec in sources.items() if isinstance(spec, dict)
                       and spec.get("kind") == "derived" and
                       (spec.get("from") in unavailable or
                        (isinstance(spec.get("join"), dict) and spec["join"].get("source") in unavailable))}
            for name in blocked:
                del sources[name]
            unavailable = blocked
    if isinstance(sources, dict):
        for spec in sources.values():
            if isinstance(spec, dict) and spec.get("kind") == "browser":
                # Drop any DOM cached by an older, script-capable reader.
                spec["reader"] = "static-html"
    return validate_catalog(sources)


def validate_catalog(sources):
    if not isinstance(sources, dict) or len(sources) > 32:
        raise ValueError("Expected a map of at most 32 sources")
    for name, spec in sources.items():
        if name in ("repo", "mine") or not name.isidentifier() or not isinstance(spec, dict):
            raise ValueError("Expected a named source definition")
        if spec.get("kind") not in ("csv", "sqlite", "json", "https", "derived", "mcp", "browser", "agent", "session", "shared") or not isinstance(spec.get("title"), str):
            raise ValueError(f"Invalid kind or title in {name}")
        if spec.get("kind") != "derived" and not isinstance(spec.get("fields"), dict):
            raise ValueError(f"Missing fields for {name}")
    sources = compose.compile_catalog(sources)
    for name, spec in sources.items():
        fields = spec.get("fields")
        if not isinstance(fields, dict) or not 1 <= len(fields) <= MAX_FIELDS:
            raise ValueError(f"{name} needs 1 to {MAX_FIELDS} fields")
        if not all(key and value in ("boolean", "number", "text") for key, value in fields.items()):
            raise ValueError(f"Invalid fields in {name}")
        identity = spec.get("identity", [])
        if (not isinstance(identity, list) or not all(isinstance(k, str) and k in fields for k in identity)
                or len(identity) != len(set(identity))):
            raise ValueError(f"Invalid identity for {name}")
        reviews.validate(spec)
        ttl = spec.get("ttl", 60)
        if type(ttl) is not int or not 0 <= ttl <= 86400:
            raise ValueError(f"Invalid ttl for {name}")
        if "delta" in spec:
            delta = spec["delta"]
            if (not identity or spec["kind"] != "https" or not isinstance(spec.get("key"), str)
                    or not isinstance(delta, dict)
                    or not all(isinstance(delta.get(k), str) and delta[k] for k in ("param", "next", "deleted"))):
                raise ValueError(f"Invalid delta configuration for {name}")
    return sources


def collect(spec, checkpoint, *, name=None, database=None):
    batch = Batch()
    try:
        if spec["kind"] != "agent":
            batch.rows = project(spec, checkpoint, batch)
        if "acquire" in spec and batch.mode != "unchanged":
            if not name or not database or database == ":memory:":
                raise ValueError("Acquisition needs a persistent profile and explicit consent")
            if spec["kind"] != "agent":
                batch.candidates = digest(batch.rows)
                if checkpoint and checkpoint.get("candidates") == batch.candidates:
                    # Reuse the approved selection without keeping rejected records.
                    batch.mode = "reused"
                    batch.rows = []
                    return batch
            chosen = runtime.acquire(name, spec, batch.rows, batch, database)
            if not isinstance(chosen, list):
                raise ValueError("An acquisition must return an array of records")
            batch.rows = normalize(spec["fields"], chosen) if spec["kind"] == "agent" else chosen
        if batch.removed:
            fields = {key: spec["fields"][key] for key in spec["identity"]}
            batch.removed = normalize(fields, batch.removed)
    except (OSError, HTTPException, sqlite3.Error, ValueError, TypeError, KeyError, IndexError,
            csv.Error, RecursionError, OverflowError) as error:
        batch.error = str(error) or "Source read failed"
    return batch


class Registry:
    """One coordinator per profile. No timers or polling between requests."""

    def __init__(self, path, database=":memory:"):
        self.path = path
        self.database = database
        self.shared = {}
        self.store = Store(database)
        self.reviews = reviews.Reviews(self.store.db)
        self.review_jobs = {}
        folder = None if database == ":memory:" else Path(database).parent / "connectors"
        self.packages = connectors.Packages(folder, self.store.db)
        self.notice = ""
        self.sources = {}
        self.views = {}
        self.names = []
        self.active = []
        self.error = ""

    def close(self):
        self.store.close()

    def request(self, names, refresh=False, window=""):
        if window is not None:
            # Process providers get no window-close event. Bound the selection history.
            self.views.pop(window, None)
            self.views[window] = list(dict.fromkeys(names))
            if len(self.views) > 32:
                del self.views[next(iter(self.views))]
        self.names = list(dict.fromkeys(name for view in self.views.values() for name in view))
        try:
            sources = catalog(self.path, self.packages)
            self.shared = {}
            # Only catalog views need the discovery list. Installed shared
            # schemas are checked independently on every registry read.
            for schema in discover() if not names or [] in self.views.values() else ():
                key = schema["app"] + "_" + schema["dataset"]
                try:
                    connectors.validate(schema)
                    validate_catalog({key: schema})
                except (KeyError, ValueError, TypeError):
                    continue
                if key not in sources and key not in self.packages.items and len(key) <= 48:
                    self.shared[key] = schema
        except (KeyError, OSError, ValueError, TypeError, RecursionError, RuntimeError) as error:
            self.error = str(error)
            self.names = []
            self.active = []
            return {}
        self.error = ""
        states = self.store.register(sources)
        self.sources = sources
        self.active = compose.plan(sources, self.names)
        jobs = {}
        now = time.time()
        # Only the requesting window may initiate reads. Other selections
        # participate in local recomputation and receive shared updates.
        for name in compose.plan(sources, names):
            if sources[name]["kind"] == "derived":
                continue
            spec = sources[name]
            state = states[name]
            age = now - state.get("checked", 0)
            retry = state.get("limited_until" if refresh else "retry", 0)
            if now < retry <= now + 86400:
                continue
            if not refresh and not state.get("error") and 0 <= age < spec.get("ttl", 60):
                continue
            jobs[name] = (spec, state)
        return jobs

    def manage(self, command):
        self.notice = ""
        try:
            if "install" in command:
                package = json.loads(command["install"])
                if not isinstance(package, dict) or len(package) != 1:
                    raise ValueError("Paste one named connector")
                name, spec = next(iter(package.items()))
                if name in self.sources or name in self.packages.items:
                    raise ValueError("Choose an unused name")
                validate_catalog(package)
                self.packages.install(name, spec)
                self.notice = "Saved. Review access before opening this source."
            elif "acquisition" in command:
                self.packages.authorize_acquisition(command["acquisition"], command["fingerprint"],
                                                     command.get("allow") is True)
                self.notice = "Agent permission updated."
            elif "grant" in command:
                self.packages.grant(command["grant"], command["fingerprint"], command.get("allow") is True)
                self.notice = "Read access updated."
        except (KeyError, ValueError, OSError, TypeError, RuntimeError) as error:
            self.notice = "Could not update connector: " + str(error)
        self.request([], window=None)

    def snapshot(self, pending=(), inspect=None, *, traces=None):
        self.review_jobs = {}
        if self.error:
            return {"error": self.error, "catalog": {}, "results": {}, "packages": self.packages.items}
        writable = any(self.sources[name]["kind"] == "derived" for name in self.active)
        inspections = {}
        try:
            with self.store.snapshot(self.sources, writable=writable) as states:
                waiting = compose.materialize(self.store, self.sources, states, self.active, pending)
                results = {name: self.store.result(name, states[name]) if name in states
                           else {"error": "Source isn't registered"} for name in self.names}
                for name in waiting.intersection(results):
                    results[name]["updating"] = True
                for window, selection in ({"": inspect} if inspect else traces or {}).items():
                    target = selection.get("source")
                    if target not in self.views.get(window, []) or target not in states or target in waiting:
                        inspections[window] = {"error": "Wait for the selected source to finish loading."}
                        continue
                    revision = selection.get("revision", states[target].get("revision"))
                    try:
                        inspections[window] = compose.trace(self.store, self.sources, states, target,
                                                            selection.get("row"), revision)
                    except ValueError as error:
                        inspections[window] = {"error": str(error)}
        except ValueError as error:
            return {"error": str(error), "catalog": {}, "results": {}}
        public = {}
        for name, spec in self.sources.items():
            item = {k: spec[k] for k in ("title", "kind", "fields")}
            stats = states[name]
            sync = {k: stats[k] for k in ("mode", "requests", "bytes", "revision") if k in stats}
            if spec["kind"] == "derived":
                item["parents"] = compose.dependencies(spec)
                item["operation"] = compose.describe(spec)
                sync["inputs"] = stats.get("inputs", {})
                sync["outdated"] = any(sync["inputs"].get(p) != states[p].get("revision")
                                       or public[p]["sync"].get("outdated")
                                       or public[p]["sync"]["failed"] for p in item["parents"])
            else:
                sync["ttl"] = spec.get("ttl", 60)
            sync["failed"] = bool(stats.get("error"))
            for key in ("checked", "changed", "retry"):
                if stats.get(key):
                    sync[key] = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(stats[key]))
            item["sync"] = sync
            if "acquire" in spec or "review" in spec:
                item["activity"] = self.store.recent(name)
            if spec.get("review"):
                item["review_external"] = "_model" in spec
                item["review"] = spec["review"].get("mode", "on_change")
                if name in results:
                    info, jobs = self.reviews.describe(name, spec, results[name])
                    results[name]["review"] = info
                    # Only enrich the published copy. Cached rows and revisions stay deterministic.
                    for decision in info["items"]:
                        for inspection in inspections.values():
                            if not inspection.get("steps"):
                                continue
                            first = inspection["steps"][0]
                            if first["source"] == name and first["row"] == decision["row"]:
                                first["review"] = decision
                        row = results[name]["rows"][decision["row"] - 1]
                        row["$review"] = decision.get("override") or decision.get("verdict", "pending")
                    self.review_jobs[name] = info, jobs
            public[name] = item
        payload = {"catalog": public, "results": results}
        if self.shared:
            payload["shared"] = {k: {"title": v["title"], "app": v["app"], "dataset": v["dataset"],
                                     "manifest": json.dumps({k: v})} for k, v in self.shared.items()}
        if self.packages.items:
            payload["packages"] = {}
            for key, package in self.packages.items.items():
                item = dict(package)
                if "acquisition" in item:
                    used, total = self.reviews.count("@acquire/" + key)
                    item["acquisition"] = dict(item["acquisition"], used=used,
                                               remaining=max(0, min(reviews.DAILY - total,
                                                                    item["acquisition"]["daily"] - used)))
                    if key in self.sources:
                        item["acquisition"]["cost"] = host.estimate(self.sources[key].get("_acquire"), used)
                    if key in results:
                        results[key]["acquisition"] = item["acquisition"]
                payload["packages"][key] = item
        if self.notice:
            payload["notice"] = self.notice
        if inspect:
            payload["trace"] = inspections[""]
        if traces:
            payload["traces"] = inspections
        return payload

    def fetch(self, names, refresh=False):
        for name, job in self.request(names, refresh).items():
            self.store.apply(name, *job, collect(*job, name=name, database=self.database))
        return self.snapshot()


def read_requests(events, owner):
    try:
        for line in sys.stdin:
            request = json.loads(line)
            message = request.get("message")
            if request.get("from") != owner or not isinstance(message, dict):
                continue
            window = message.get("window", "")
            if not isinstance(window, str) or len(window) > 64:
                continue
            if any(k in message for k in ("trace", "grant", "install", "assistant", "acquisition", "delivery")):
                events.put(message)
                continue
            names = message.get("sources")
            if names == {}:
                # Luau's empty table can be encoded as either an object or array.
                names = []
            if isinstance(names, list) and len(names) <= MAX_SOURCES and all(isinstance(n, str) for n in names):
                events.put((names, message.get("refresh") is True, window))
    finally:
        events.put(None)


def serve(registry, *, owner):
    """Serve a single trusted mod over the Moonframe process protocol."""
    if not isinstance(owner, str) or not owner:
        raise ValueError("Choose the trusted mod that owns the provider")
    with ThreadPoolExecutor(max_workers=2) as inference:
        run(registry, inference, owner)


def run(registry, inference, owner):
    events = Queue()
    delivery = Delivery(registry, inference, events)
    assistant = reviews.Assistant(registry, inference, events)
    closed = False
    pending = {}
    last = {}
    traces = {}

    def publish():
        busy = {name for future, (name, spec, _) in pending.items()
                if not future.cancelled() and registry.sources.get(name) == spec}
        payload = registry.snapshot(busy, traces=traces)
        inspections = payload.pop("traces", {})
        assistant.update(payload, closed)
        results = payload.pop("results")
        # Deliver each board separately so more windows cannot push one
        # publish over Moonframe's size limit. The catalog stays shared.
        for window, names in (registry.views or {"": []}).items():
            view = dict(payload, results={n: results[n] for n in names if n in results})
            if names:
                view.pop("shared", None)
            if window:
                view["window"] = window
            if window in traces:
                view["trace"] = inspections.get(window, {"error": "Refresh the board."})
            delivery.display(window, view)
            if view != last.get(window):
                print(json.dumps(view), flush=True)
                last[window] = view

    registry.request([], window=None)
    publish()
    Thread(target=read_requests, args=(events, owner), daemon=True).start()
    with ThreadPoolExecutor(max_workers=MAX_SOURCES) as pool:
        while not closed or pending or assistant.future or delivery.future:
            event = events.get()
            if event is None:
                closed = True
            elif event is delivery.future:
                delivery.complete()
                publish()
            elif event is assistant.future:
                assistant.complete()
                publish()
            elif isinstance(event, dict):
                window = event.get("window", "")
                if "delivery" in event:
                    delivery.handle(window, event["delivery"])
                elif isinstance(event.get("trace"), dict) and window in registry.views:
                    traces[window] = event["trace"]
                elif isinstance(event.get("assistant"), dict):
                    assistant.handle(event["assistant"])
                elif "grant" in event or "install" in event or "acquisition" in event:
                    registry.manage(event)
                publish()
            elif isinstance(event, tuple):
                jobs = registry.request(*event)
                delivery.previews.pop(event[2], None)
                delivery.status.pop(event[2], None)
                traces.pop(event[2], None)
                if event[2]:
                    last.pop(event[2], None)
                for retired in last.keys() - registry.views.keys():
                    del last[retired]
                    traces.pop(retired, None)
                    delivery.status.pop(retired, None)
                    delivery.previews.pop(retired, None)
                for future, (name, spec, _) in list(pending.items()):
                    if name not in registry.active or registry.sources.get(name) != spec:
                        future.cancel()
                    elif not future.cancelled():
                        jobs.pop(name, None)
                for name, job in jobs.items():
                    future = pool.submit(collect, *job, name=name, database=registry.database)
                    pending[future] = (name, *job)
                    future.add_done_callback(events.put)
                # Publish any local snapshot immediately while workers refresh it.
                cold = {name for name, (_, state) in jobs.items() if "order" not in state}
                if not cold or set(event[0]) - cold:
                    publish()
            else:
                name, spec, state = pending.pop(event)
                if not event.cancelled() and registry.sources.get(name) == spec:
                    registry.store.apply(name, spec, state, event.result())
                    if not registry.names or name in registry.active:
                        publish()
