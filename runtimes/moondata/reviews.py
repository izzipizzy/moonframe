"""Explicit model review grants, persistent per-record results and hard call limits."""

import datetime
import json
import os
import platform
import shutil
import sqlite3
import subprocess
import sys
from pathlib import Path

from . import host
from .store import CONSENT_VERSION, digest, log_activity

SCRIPT = Path(__file__).with_name("LocalModel.swift")
MODEL = "Apple Foundation Models"
VERDICTS = ("keep", "check", "skip")
DAILY = 40


def available():
    return sys.platform == "darwin" and platform.machine() == "arm64" and bool(shutil.which("swift"))


def generate(mode, prompt):
    if not available():
        raise ValueError("Local AI requires Apple Intelligence, macOS 26+ and Swift")
    try:
        result = subprocess.run(["/usr/bin/swift", str(SCRIPT), mode], text=True, input=prompt,
                                capture_output=True, check=True, timeout=80,
                                env={"PATH": os.defpath, "HOME": str(Path.home())})
        output = json.loads(result.stdout)
        if not isinstance(output, dict):
            raise ValueError("Expected a structured answer")
        return output
    except (OSError, subprocess.SubprocessError, json.JSONDecodeError):
        raise ValueError("Local inference failed. Check Apple Intelligence and Swift.") from None


def draft(request):
    """Model output is a proposal. The user supplies every destination."""
    proposal = generate("draft", request["description"])
    kind = proposal["kind"]
    fields = {c["name"]: c["kind"] for c in proposal["columns"]}
    spec = {"kind": kind, "url": request["url"], "title": proposal["title"], "fields": fields}
    if kind == "mcp":
        spec["resource"] = request["resource"]
    if kind == "browser":
        spec["table"] = 1
    elif proposal.get("key"):
        spec["key"] = proposal["key"]
    return json.dumps({request["name"]: spec}, indent=2)


def validate(spec):
    policy = spec.get("review")
    if "review" not in spec:
        return
    if not isinstance(policy, dict) or not spec.get("identity"):
        raise ValueError("Review requires a policy and stable identity")
    if policy.keys() - {"fields", "prompt", "mode", "daily", "where", "model"} or "$review" in spec["fields"]:
        raise ValueError("Unexpected review options or reserved $review column")
    prompt, fields = policy.get("prompt"), policy.get("fields")
    if not isinstance(prompt, str) or not 1 <= len(prompt) <= 1024:
        raise ValueError("Provide a review criterion of at most 1024 characters")
    if (not isinstance(fields, list) or not fields
            or not all(isinstance(f, str) and f in spec["fields"] for f in fields)
            or len(fields) != len(set(fields))):
        raise ValueError("Select review input fields")
    limit = policy.get("daily")
    if type(limit) is not int or not 1 <= limit <= DAILY:
        raise ValueError(f"Choose a daily call limit from 1 to {DAILY}")
    if policy.get("mode", "on_change") not in ("on_change", "every_sync"):
        raise ValueError("Invalid review schedule")
    where = policy.get("where", {})
    if (not isinstance(where, dict) or any(k not in spec["fields"] for k in where)
            or any(type(v) not in (str, bool, float, int) for v in where.values())):
        raise ValueError("Unknown review filter field")


def validate_answer(answer, record):
    if answer.get("verdict") not in VERDICTS:
        raise ValueError("Invalid review verdict")
    reason, quote = answer.get("reason"), answer.get("evidence")
    if not isinstance(reason, str) or not reason.strip() or len(reason) > 1024:
        raise ValueError("Invalid review explanation")
    if not isinstance(quote, str) or len(quote) > 512:
        raise ValueError("Invalid review quotation")
    if quote and not any(quote in str(v) for v in record.values()):
        return {"verdict": "check", "reason": "Unverified quotation. Inspect this row manually.", "evidence": ""}
    return {key: answer[key] for key in ("verdict", "reason", "evidence")}


def infer(job):
    record = job["record"]
    data = {"criterion": job["prompt"], "record": record}
    if job.get("model"):
        return validate_answer(host.model_call(job["model"], "review", data), record)
    return validate_answer(generate("review", json.dumps(data, ensure_ascii=False)), record)


class Reviews:
    def __init__(self, db):
        self.db = db
        self.version = digest([CONSENT_VERSION, MODEL, platform.release(), SCRIPT.read_text(encoding="utf-8")])
        db.executescript("""
            CREATE TABLE IF NOT EXISTS approvals (
                source TEXT PRIMARY KEY REFERENCES sources(name) ON DELETE CASCADE, policy TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS assessments (
                source TEXT REFERENCES sources(name) ON DELETE CASCADE,
                key TEXT NOT NULL, answer TEXT NOT NULL, override TEXT, approved INTEGER DEFAULT 0,
                PRIMARY KEY(source, key)
            );
            CREATE TABLE IF NOT EXISTS calls (
                day TEXT, source TEXT, used INTEGER NOT NULL, PRIMARY KEY(day, source)
            );
        """)

    def count(self, name):
        day = datetime.date.today().isoformat()
        used = dict(self.db.execute("SELECT source, used FROM calls WHERE day = ?", (day,)))
        return used.get(name, 0), sum(used.values())

    def reserve(self, name, limit, acquisition=None, review=None):
        with self.db:
            self.db.execute("BEGIN IMMEDIATE")
            if acquisition and not self.db.execute(
                    "SELECT 1 FROM acquisition WHERE name=? AND definition=?", acquisition).fetchone():
                raise ValueError("Acquisition permission changed")
            if review and not self.db.execute(
                    "SELECT 1 FROM approvals WHERE source=? AND policy=?", (name, review)).fetchone():
                raise ValueError("Review permission changed")
            used, total = self.count(name)
            if total >= DAILY or used >= limit:
                raise ValueError("Daily model call limit reached")
            if acquisition:
                log_activity(self.db, acquisition[0], "Acquisition call reserved")
            elif review:
                log_activity(self.db, name, "Review call reserved")
            self.db.execute("""INSERT INTO calls VALUES (?, ?, 1)
                ON CONFLICT(day, source) DO UPDATE SET used = used + 1""", (datetime.date.today().isoformat(), name))

    def describe(self, name, spec, result):
        policy = spec["review"]
        grant = digest([spec, self.version])
        allowed = self.db.execute("SELECT 1 FROM approvals WHERE source=? AND policy=?", (name, grant)).fetchone()
        used, total = self.count(name)
        mode = policy.get("mode", "on_change")
        info = {"allowed": bool(allowed), "grant": grant, "model": MODEL, "mode": mode,
                "fields": policy["fields"], "prompt": policy["prompt"], "daily": policy["daily"],
                "used": used, "remaining": max(0, min(DAILY - total, policy["daily"] - used)),
                "available": available(), "items": [], "pending": 0, "total": total}
        info["cost"] = host.estimate(spec.get("_model"), used)
        if "_model" in spec:
            info.update(available=True, external=True, model=host.label(spec["_model"]))
        if "_action" in spec:
            info["action"] = spec["_action"]["url"]
        if "where" in policy:
            info["filter"] = json.dumps(policy["where"], ensure_ascii=False)
        jobs = {}
        if result.get("error") or result.get("updating"):
            return info, jobs
        eligible = [(i, row) for i, row in enumerate(result.get("rows", []), 1)
                    if all(row.get(k) == v for k, v in policy.get("where", {}).items())]
        if len(eligible) > 24:
            info["error"] = "Narrow the review filter to 24 eligible rows or fewer."
            return info, jobs
        for position, row in eligible:
            record = {field: row.get(field) for field in policy["fields"]}
            identity = [row[key] for key in spec["identity"]]
            stamp = result["checked"] if mode == "every_sync" else None
            key = digest([grant, identity, record, stamp])
            item = {"key": key, "row": position, "title": " · ".join(map(str, identity))[:96]}
            saved = self.db.execute("SELECT answer, override, approved FROM assessments WHERE source=? AND key=?",
                                    (name, key)).fetchone()
            if saved:
                answer, override, approved = saved
                item.update(json.loads(answer), override=override, approved=bool(approved))
            else:
                info["pending"] += 1
            info["items"].append(item)
            jobs[key] = {"source": name, "key": key, "grant": grant, "record": record,
                         "prompt": policy["prompt"], "limit": policy["daily"], "cached": bool(saved), "model": spec.get("_model")}
        return info, jobs

    def authorize(self, name, info, command):
        if command.get("grant") != info["grant"]:
            raise ValueError("Review settings changed")
        with self.db:
            if command["action"] == "allow":
                self.db.execute("INSERT OR REPLACE INTO approvals VALUES (?, ?)", (name, info["grant"]))
            else:
                self.db.execute("DELETE FROM approvals WHERE source=?", (name,))
                self.db.execute("DELETE FROM assessments WHERE source=?", (name,))

    def save(self, job, answer):
        with self.db:
            self.db.execute("""INSERT OR REPLACE INTO assessments(source, key, answer)
                SELECT source, ?, ? FROM approvals WHERE source=? AND policy=?""",
                (job["key"], json.dumps(answer), job["source"], job["grant"]))

    def decide(self, job, action):
        if not job["cached"]:
            raise ValueError("No current result")
        with self.db:
            if action in VERDICTS:
                self.db.execute("UPDATE assessments SET override=?, approved=0 WHERE source=? AND key=?",
                                (action, job["source"], job["key"]))
            elif action in ("approve", "withdraw"):
                self.db.execute("UPDATE assessments SET approved=? WHERE source=? AND key=?",
                                (action == "approve", job["source"], job["key"]))
            else:
                raise ValueError("Invalid review action")

    def approved(self, jobs):
        """Explicit local handoff. Only current rows approved by a human can leave."""
        for job in jobs.values():
            row = self.db.execute("SELECT answer, override FROM assessments WHERE source=? AND key=? AND approved=1",
                                  (job["source"], job["key"])).fetchone()
            if row:
                answer = json.loads(row[0])
                yield {"record": job["record"], "decision": row[1] or answer["verdict"],
                       "assessment": answer, "override": row[1]}


class Assistant:
    """Run one bounded task at a time, outside the provider's SQLite transactions."""

    def __init__(self, registry, pool, events):
        self.registry = registry
        self.reviews = registry.reviews
        self.pool = pool
        self.events = events
        self.future = None
        self.job = None
        self.failure = ""
        self.proposal = ""
        self.blocked = {}

    def start(self, job):
        if self.future:
            raise ValueError("A model call is already running")
        if not job.get("model") and not available():
            raise ValueError("On-device AI requires Apple Intelligence and Swift")
        self.reviews.reserve(job["source"], job["limit"], review=job.get("grant"))
        self.job = job
        self.future = self.pool.submit(draft if "description" in job else infer, job)
        self.future.add_done_callback(self.events.put)

    def handle(self, command):
        self.failure = ""
        try:
            if "draft" in command:
                self.proposal = ""
                draft_input = command["draft"]
                if not isinstance(draft_input, dict) or not 1 <= len(draft_input["description"]) <= 1024:
                    raise ValueError("Describe the connector in up to 1024 characters")
                self.start(dict(draft_input, source="@draft", limit=10, model=None))
                return
            name, action = command["name"], command["action"]
            info, jobs = self.registry.review_jobs[name]
            if action in ("allow", "revoke", "rerun"):
                self.blocked.pop(name, None)
            if action in ("allow", "revoke"):
                self.reviews.authorize(name, info, command)
            elif info["allowed"]:
                job = jobs[command["key"]]
                if self.job and self.job.get("key") == job["key"]:
                    raise ValueError("Wait for the current assessment to finish")
                if action == "rerun":
                    self.reviews.decide(job, "withdraw")
                    self.start(job)
                else:
                    self.reviews.decide(job, action)
        except (KeyError, TypeError, ValueError, sqlite3.Error) as error:
            self.failure = str(error)

    def complete(self):
        try:
            answer = self.future.result()
            if "description" in self.job:
                self.proposal = answer
            else:
                self.reviews.save(self.job, answer)
        except (ValueError, KeyError, TypeError, IndexError, OSError, sqlite3.Error, RecursionError) as error:
            if "description" in self.job:
                self.failure = str(error)
            else:
                self.blocked[self.job["source"]] = str(error)
        self.future = self.job = None

    def update(self, payload, closed):
        for name, (info, jobs) in self.registry.review_jobs.items():
            if (not closed and not self.future and name not in self.blocked and info["allowed"]
                    and info["pending"] and info["remaining"]):
                try:
                    self.start(next(j for j in jobs.values() if not j["cached"]))
                except (ValueError, sqlite3.Error) as error:
                    self.blocked[name] = str(error)
            if name in self.blocked:
                info["failure"] = self.blocked[name]
        if self.failure:
            payload["model_error"] = self.failure
        if self.job:
            payload["running"] = self.job["source"]
            if "key" in self.job:
                payload["running_key"] = self.job["key"]
        if self.proposal:
            payload["proposal"] = self.proposal
