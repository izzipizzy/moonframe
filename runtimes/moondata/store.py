"""SQLite ownership stays on the coordinator thread. Workers only return batches."""

import hashlib
import json
import os
import sqlite3
import time
from collections import Counter
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path

MAX_ROWS = 200
# Approvals made through the former inter-mod message handler cannot
# establish that the user pressed a button.
CONSENT_VERSION = "direct-provider-buttons-v1"


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()


def database_path(registry):
    base = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state")
    scope = digest([str(registry.resolve()), os.environ.get("MOONFRAME_PROFILE", "studio")])
    folder = base / "moonframe" / "studio" / scope
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    return folder / "sources.sqlite"


@dataclass
class Batch:
    rows: list = field(default_factory=list)
    candidates: str = ""
    removed: list = field(default_factory=list)
    mode: str = "snapshot"
    cursor: str = ""
    etag: str = ""
    modified: str = ""
    requests: int = 0
    received: int = 0
    error: str = ""
    retry_after: int = 0


def row_key(row, fields):
    values = [row.get(key) for key in fields]
    if any(value is None or value == "" for value in values):
        raise ValueError("A record is missing its identity")
    return digest(values)


def reconcile(previous, batch, fields):
    """A complete snapshot defines order. A delta keeps order and appends new keys."""
    records = previous.copy() if batch.mode == "delta" else {}
    seen, occurrences = set(), Counter()
    for row in batch.rows:
        if fields:
            key = row_key(row, fields)
        else:
            # Without a natural key, identical rows are distinct occurrences.
            content = digest(row)
            occurrences[content] += 1
            key = f"{content}:{occurrences[content]}"
        if key in seen:
            raise ValueError("Duplicate identity in source")
        seen.add(key)
        records[key] = row
    for row in batch.removed:
        key = row_key(row, fields)
        if key in seen:
            raise ValueError("Conflicting or duplicate deletion")
        seen.add(key)
        records.pop(key, None)
    if len(records) > MAX_ROWS or len(json.dumps(list(records.values()))) > 160_000:
        raise ValueError("Combined result exceeds Studio limits")
    return records


def log_activity(db, source, event):
    """Store recent operations, without prompts, record contents or credentials."""
    db.execute("INSERT INTO activity (source, at, event) VALUES (?, ?, ?)", (source, int(time.time()), event))
    db.execute("""DELETE FROM activity WHERE source=? AND id NOT IN
        (SELECT id FROM activity WHERE source=? ORDER BY id DESC LIMIT 12)""", (source, source))


class Store:
    def __init__(self, path):
        self.db = sqlite3.connect(path, timeout=2)
        self.db.executescript("""
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS sources (
                name TEXT PRIMARY KEY, definition TEXT NOT NULL, state TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS activity (
                id INTEGER PRIMARY KEY, source TEXT REFERENCES sources(name) ON DELETE CASCADE,
                at INTEGER NOT NULL, event TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS records (
                source TEXT REFERENCES sources(name) ON DELETE CASCADE,
                id TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(source, id)
            );
        """)

    def close(self):
        self.db.close()

    def register(self, specs):
        definitions = {name: digest(spec) for name, spec in specs.items()}
        with self.db:
            self.db.execute("BEGIN IMMEDIATE")
            for name, old in self.db.execute("SELECT name, definition FROM sources").fetchall():
                if definitions.get(name) != old:
                    self.db.execute("DELETE FROM sources WHERE name = ?", (name,))
            self.db.executemany(
                "INSERT OR IGNORE INTO sources VALUES (?, ?, '{}')", definitions.items()
            )
            return {name: json.loads(state) for name, state in self.db.execute("SELECT name, state FROM sources")}

    @contextmanager
    def snapshot(self, specs, *, writable):
        # Another process may update the same profile. Read order, checkpoint
        # and payloads in one transaction, and never cross a configuration change.
        with self.db:
            self.db.execute("BEGIN IMMEDIATE" if writable else "BEGIN")
            stored = {name: (definition, state) for name, definition, state in
                      self.db.execute("SELECT name, definition, state FROM sources")}
            states = {}
            for name, spec in specs.items():
                definition, state = stored.get(name, (None, "{}"))
                if definition != digest(spec):
                    raise ValueError("Source definitions changed. Refresh the board.")
                states[name] = json.loads(state)
            yield states

    def recent(self, name):
        return [f"{time.strftime('%b %d %H:%M', time.localtime(at))} · {event}" for at, event in
                self.db.execute("SELECT at, event FROM activity WHERE source=? ORDER BY id DESC LIMIT 6", (name,))]

    def record(self, name, key):
        row = self.db.execute("SELECT payload FROM records WHERE source = ? AND id = ?", (name, key)).fetchone()
        if not row:
            raise ValueError("Input record no longer available")
        return json.loads(row[0])

    def records(self, name, state):
        rows = dict(self.db.execute("SELECT id, payload FROM records WHERE source = ?", (name,)))
        return {key: json.loads(rows[key]) for key in state.get("order", [])}

    def apply(self, name, spec, before, batch):
        # No I/O to the upstream while the transaction is open. Ignore late
        # responses after another process advanced the cursor or changed config.
        with self.db:
            self.db.execute("BEGIN IMMEDIATE")
            current = self.db.execute(
                "SELECT definition, state FROM sources WHERE name = ?", (name,)
            ).fetchone()
            if not current or current[0] != digest(spec) or json.loads(current[1]) != before:
                return
            state = before.copy()
            state["requests"] = state.get("requests", 0) + batch.requests
            state["bytes"] = state.get("bytes", 0) + batch.received
            now = time.time()
            if not batch.error and batch.mode not in ("unchanged", "reused"):
                try:
                    self.replace_rows(name, spec, state, batch, now)
                except ValueError as error:
                    batch.error = str(error)
            if batch.error:
                failures = min(10, state.get("failures", 0) + 1)
                delay = max(batch.retry_after, min(3600, 5 * 2 ** (failures - 1)))
                state.update(error=batch.error, failures=failures, retry=now + delay,
                             limited_until=now + batch.retry_after)
            else:
                state.update(checked=now, mode=batch.mode, error="", failures=0, retry=0, limited_until=0)
                if batch.candidates:
                    state.update(candidates=batch.candidates)
                if batch.mode == "reused":
                    state.update(etag=batch.etag, modified=batch.modified)
                if batch.mode == "unchanged":
                    state.update(etag=batch.etag or before.get("etag", ""),
                                 modified=batch.modified or before.get("modified", ""))
            if "acquire" in spec or "review" in spec:
                status = "read failed" if batch.error else batch.mode
                log_activity(self.db, name, f"{status} · {batch.requests} requests · {batch.received} B")
            self.save(name, state)

    def save(self, name, state):
        self.db.execute("UPDATE sources SET state = ? WHERE name = ?", (json.dumps(state), name))

    def replace_rows(self, name, spec, state, batch, now):
        """Reconcile within the caller's transaction, after all inputs validate."""
        previous = self.records(name, state)
        records = reconcile(previous, batch, spec.get("identity", []))
        removed = previous.keys() - records.keys()
        writes = [(name, key, json.dumps(row)) for key, row in records.items()
                  if row != previous.get(key)]
        self.db.executemany(
            "DELETE FROM records WHERE source = ? AND id = ?",
            ((name, key) for key in removed),
        )
        self.db.executemany("""
            INSERT INTO records VALUES (?, ?, ?)
            ON CONFLICT(source, id) DO UPDATE SET payload = excluded.payload
        """, writes)
        if writes or removed or list(records) != state.get("order"):
            state["revision"] = state.get("revision", 0) + 1
            state["changed"] = now
        state.update(order=list(records), cursor=batch.cursor,
                     etag=batch.etag, modified=batch.modified)

    def result(self, name, state):
        result = {k: state[k] for k in ("revision", "changed", "checked", "mode", "requests", "bytes")
                  if k in state}
        if "order" in state:
            result["rows"] = list(self.records(name, state).values())
            result["updated"] = time.strftime("%H:%M:%S", time.localtime(state["checked"]))
        if state.get("error"):
            result["error"] = state["error"]
        return result
