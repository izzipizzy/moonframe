"""Shared Moonframe runtime for source packages and acquisition."""

import json
import sqlite3
from contextlib import closing

from . import check_schema, host
from .store import digest


def bind(spec):
    """Resolve host-selected capabilities before hashing the package."""
    if "luau" in spec:
        program = spec["luau"]
        if not isinstance(program, str) or not 1 <= len(program.encode()) <= 16384:
            raise ValueError("Supply up to 16 KiB of Luau")
        if spec["kind"] not in ("json", "https", "mcp") or "delta" in spec:
            raise ValueError("Luau accepts complete JSON or MCP snapshots")
    if spec["kind"] == "shared":
        check_schema(spec)
    if spec["kind"] == "session":
        page = host.binding("sessions", spec["session"])
        if set(spec["fields"]) != set(page["columns"]):
            raise ValueError("Session fields must match the host's column selectors")
        spec["_session"] = page
    if "acquire" in spec:
        policy = spec["acquire"]
        if (not isinstance(policy, dict) or set(policy) != {"prompt", "daily", "model"}
                or not isinstance(policy["prompt"], str) or not 1 <= len(policy["prompt"]) <= 1024
                or type(policy["daily"]) is not int or not 1 <= policy["daily"] <= 40
                or "delta" in spec or not spec.get("identity")):
            raise ValueError("Acquisition needs a criterion, a model, a daily limit and stable snapshot identities")
        if policy["model"] != "local":
            spec["_acquire"] = host.binding("models", policy["model"])
        if spec["kind"] == "agent" and spec.get("_acquire", {}).get("kind") != "agent":
            raise ValueError("An autonomous fetch requires a host-configured agent")
    elif spec["kind"] == "agent":
        raise ValueError("An agent requires an acquisition policy")
    policy = spec.get("review")
    if isinstance(policy, dict) and "model" in policy:
        spec["_model"] = host.binding("models", policy["model"])
    if "action" in spec:
        if not policy:
            raise ValueError("External actions need a review policy")
        spec["_action"] = host.binding("actions", spec["action"])


def describe(spec, item):
    if spec["kind"] == "shared":
        item["target"] = spec["app"] + " / " + spec["dataset"]
    if "_session" in spec:
        page = spec["_session"]
        item["target"] = f'{page["url"]} · account {page["account"]}'
        item["resources"] = ", ".join(page.get("resources", []))
    if "luau" in spec:
        item["program"] = spec["luau"]
    if "acquire" in spec:
        item["acquisition"] = dict(spec["acquire"])
        model = spec.get("_acquire")
        item["acquisition"]["destination"] = host.label(model) if model else "Apple Foundation Models"
        if model and "usd_per_call" in model:
            item["acquisition"]["cost"] = f'Estimated ${model["usd_per_call"]:.4f} per call'
        if spec["kind"] == "agent":
            item["target"] = model["url"]
    if "_action" in spec:
        item["action"] = spec["_action"]["url"]


def reserve(db_path, name, spec):
    from . import reviews
    with closing(sqlite3.connect(db_path, timeout=2)) as db:
        # Use a worker-owned connection, never the coordinator's connection.
        engine = reviews.Reviews(db)
        engine.reserve("@acquire/" + name, spec["acquire"]["daily"],
                       acquisition=(name, digest(spec)))


def acquire(name, spec, rows, batch, db_path):
    from .reviews import generate
    policy = spec["acquire"]
    model = spec.get("_acquire")
    data = {"criterion": policy["prompt"]}
    if spec["kind"] == "agent":
        data["fields"] = spec["fields"]
        reserve(db_path, name, spec)
        return host.model_call(model, "acquire", data, batch)["rows"]
    if not rows:
        return []
    if len(rows) > 40:
        raise ValueError("Narrow the acquisition to at most 40 candidate rows")
    data["records"] = rows
    reserve(db_path, name, spec)
    response = (host.model_call(model, "select", data, batch) if model
                else generate("select", json.dumps(data)))
    indices = response.get("indices")
    if (not isinstance(indices, list) or any(type(i) is not int or not 1 <= i <= len(rows) for i in indices)
            or len(indices) != len(set(indices))):
        raise ValueError("Invalid model selection")
    return [rows[i - 1] for i in indices]
