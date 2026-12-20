"""One preview, one human confirmation, one outbound webhook attempt."""

import json
import secrets
import sqlite3
import time

from . import host
from .store import digest, log_activity


class Delivery:
    def __init__(self, registry, pool, events):
        self.registry = registry
        self.db = registry.store.db
        self.pool = pool
        self.events = events
        self.future = None
        self.previews = {}
        self.status = {}
        self.db.execute("""CREATE TABLE IF NOT EXISTS deliveries (
            token TEXT PRIMARY KEY, source TEXT NOT NULL, started INTEGER NOT NULL, status TEXT NOT NULL
        )""")

    def current(self, name, key):
        spec = self.registry.sources[name]
        target = spec["_action"]
        if host.binding("actions", spec["action"]) != target:
            raise ValueError("The action changed. Reload and review the connector.")
        saved = self.db.execute("SELECT definition, state FROM sources WHERE name=?", (name,)).fetchone()
        if not saved or saved[0] != digest(spec):
            raise ValueError("The source changed. Refresh the board.")
        state = json.loads(saved[1])
        result = self.registry.store.result(name, state)
        info, jobs = self.registry.reviews.describe(name, spec, result)
        if not info["allowed"] or key not in jobs:
            raise ValueError("The assessment changed. Refresh and review it again.")
        record = next(self.registry.reviews.approved({key: jobs[key]}), None)
        if not record:
            raise ValueError("Approve this record for export first.")
        # Send only the approved projection and effective decision.
        payload = {"record": record["record"], "decision": record["decision"]}
        token = digest([name, key, target["url"], payload])
        return target, payload, token

    def handle(self, window, command):
        try:
            if window not in self.registry.views or not isinstance(command, dict):
                raise ValueError("Open the board to preview this action.")
            preview = self.previews.pop(window, None)
            if command.get("cancel"):
                self.status.pop(window, None)
                return
            if self.future:
                raise ValueError("A delivery is in progress.")
            name, key = command["name"], command["key"]
            if name not in self.registry.views[window]:
                raise ValueError("Select this source before sending.")
            with self.db:
                self.db.execute("BEGIN IMMEDIATE")
                target, payload, token = self.current(name, key)
                prior = self.db.execute("SELECT status FROM deliveries WHERE token=?", (token,)).fetchone()
                if prior:
                    raise ValueError("Already attempted · " + prior[0] + ". Check the destination.")
                if "confirm" not in command:
                    self.previews[window] = (name, key, token, secrets.token_hex(16), time.monotonic() + 120,
                                             target["url"], json.dumps(payload, ensure_ascii=False))
                    self.status.pop(window, None)
                    return
                if (not preview or preview[:3] != (name, key, token) or preview[3] != command["confirm"]
                        or preview[4] < time.monotonic()
                        or preview[5:] != (command.get("url"), command.get("body"))):
                    raise ValueError("Preview expired or changed. Inspect the action again.")
                self.db.execute("INSERT INTO deliveries VALUES (?, ?, ?, 'outcome unknown')",
                                (token, name, int(time.time())))
                log_activity(self.db, name, "Confirmed POST")
                self.db.execute("UPDATE assessments SET approved=0 WHERE source=? AND key=?", (name, key))
            self.status[window] = "Sending approved record…"
            self.active = token, window, name, digest(self.registry.sources[name])
            self.future = self.pool.submit(host.post, target, payload, key=token)
            self.future.add_done_callback(self.events.put)
        except (KeyError, TypeError, ValueError, sqlite3.Error) as error:
            self.status[window] = str(error) if isinstance(error, ValueError) else "Cannot verify this action."

    def complete(self):
        token, window, name, definition = self.active
        try:
            self.future.result()
            status = "accepted"
        except Exception:
            status = "outcome unknown"
        self.future = None
        self.status[window] = ("Destination accepted the record." if status == "accepted"
                               else "Delivery uncertain. Check the destination. Studio will not retry.")
        with self.db:
            self.db.execute("UPDATE deliveries SET status=? WHERE token=?", (status, token))
            if self.db.execute("SELECT 1 FROM sources WHERE name=? AND definition=?", (name, definition)).fetchone():
                log_activity(self.db, name, "POST · " + status)

    def display(self, window, view):
        if window in self.status:
            view["delivery_status"] = self.status[window]
        if window in self.previews:
            name, key, _, nonce, deadline, url, body = self.previews[window]
            review = view["results"].get(name, {}).get("review", {})
            if (time.monotonic() >= deadline or not review.get("allowed")
                    or not any(i["key"] == key and i.get("approved") for i in review["items"])):
                del self.previews[window]
                view["delivery_status"] = "Preview expired or changed. Inspect the action again."
                return
            view["preview"] = {"name": name, "key": key, "nonce": nonce, "url": url, "body": body}
