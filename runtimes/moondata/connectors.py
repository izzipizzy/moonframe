"""Capability-limited manifests. Only a metered transform can execute package code."""

import json
import os
from html.parser import HTMLParser
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import Request, build_opener

from . import runtime
from .remote import MAX_BYTES, NoRedirect, retry_seconds
from .store import CONSENT_VERSION, digest

PROTOCOL = "2025-06-18"


def endpoint(url):
    if not isinstance(url, str):
        raise ValueError("Missing HTTPS endpoint")
    parts = urlsplit(url)
    if (parts.scheme != "https" or not parts.hostname or parts.username is not None
            or parts.fragment or any(ord(c) < 33 for c in url)):
        raise ValueError("Expected an HTTPS endpoint without credentials or fragment")
    return url


def validate(spec):
    if not isinstance(spec, dict):
        raise ValueError("Expected a connector object")
    kind = spec["kind"]
    options = {
        # keep-sorted start
        "agent": set(),
        "browser": {"url", "table"},
        "csv": {"path"},
        "https": {"url", "key", "delta"},
        "json": {"path", "key"},
        "mcp": {"url", "resource", "key"},
        "session": {"session"},
        "shared": {"app", "dataset"},
        "sqlite": {"path", "table"},
        # keep-sorted end
    }
    if not isinstance(kind, str) or kind not in options:
        raise ValueError("Unsupported connector type")
    unknown = spec.keys() - {"kind", "title", "fields", "ttl", "identity", "review",
                             "luau", "acquire", "action"} - options[kind]
    if unknown:
        raise ValueError("Unexpected connector settings: " + ", ".join(sorted(unknown)))
    if "key" in spec and not isinstance(spec["key"], str):
        raise ValueError("Expected a JSON key")
    if not isinstance(spec.get("title"), str) or not 1 <= len(spec["title"]) <= 100:
        raise ValueError("Provide a title up to 100 characters")
    for key in ("path", "resource", "title", "table", "key"):
        value = spec.get(key)
        if isinstance(value, str) and (not value or any(ord(c) < 32 for c in value)):
            raise ValueError(f"Invalid {key}")
    if kind in ("browser", "mcp", "https"):
        endpoint(spec["url"])
    elif kind == "shared":
        if any(not isinstance(spec.get(k), str) or not spec[k].isidentifier() for k in ("app", "dataset")):
            raise ValueError("Expected a published app and dataset")
    elif kind in ("json", "csv", "sqlite"):
        if not isinstance(spec.get("path"), str) or not Path(spec["path"]).expanduser().is_absolute():
            raise ValueError("User files require absolute paths")
    if kind == "mcp" and not isinstance(spec.get("resource"), str):
        raise ValueError("Specify one MCP resource URI")
    if kind == "browser" and (type(spec.get("table")) is not int or spec["table"] < 1):
        raise ValueError("Specify an HTML table number starting at 1")
    if kind == "sqlite" and not isinstance(spec.get("table"), str):
        raise ValueError("Specify a SQLite table")


class Packages:
    """Keep user-installed sources and their approvals outside the app checkout."""

    def __init__(self, folder, db):
        self.folder = folder
        self.db = db
        db.execute("CREATE TABLE IF NOT EXISTS grants (name TEXT PRIMARY KEY, fingerprint TEXT NOT NULL)")
        db.execute("CREATE TABLE IF NOT EXISTS acquisition (name TEXT PRIMARY KEY, definition TEXT NOT NULL)")
        self.items = {}

    def install(self, name, spec):
        if self.folder is None or not name.isidentifier() or len(name) > 48:
            raise ValueError("Use a short source identifier")
        validate(spec)
        runtime.bind(spec.copy())
        encoded = json.dumps(spec, indent=2)
        if len(encoded) > 16384 or len(list(self.folder.glob("*.json"))) >= 24:
            raise ValueError("Limit of 24 manifests, 16 KiB each")
        self.folder.mkdir(parents=True, mode=0o700, exist_ok=True)
        with (self.folder / f"{name}.json").open("x", encoding="utf-8") as output:
            output.write(encoded)

    def load(self, sources, validate_catalog):
        self.items = {}
        grants = dict(self.db.execute("SELECT name, fingerprint FROM grants"))
        acquisition = dict(self.db.execute("SELECT name, definition FROM acquisition"))
        paths = sorted(self.folder.glob("*.json"))[:24] if self.folder else []
        for path in paths:
            name = path.stem
            try:
                if path.is_symlink() or not path.is_file() or path.stat().st_size > 16384:
                    raise ValueError("Expected a regular manifest under 16 KiB")
                if name in sources or not name.isidentifier() or len(name) > 48:
                    raise ValueError("Invalid or duplicate source name")
                spec = json.loads(path.read_text(encoding="utf-8"))
                validate(spec)
                validate_catalog({name: spec})
                runtime.bind(spec)
                fingerprint = digest([CONSENT_VERSION, spec])
                allowed = grants.get(name) == fingerprint
                item = {"title": spec["title"], "kind": spec["kind"], "fingerprint": fingerprint,
                        "allowed": allowed, "target": spec.get("url") or spec.get("path"),
                        "fields": list(spec["fields"]), "ttl": spec.get("ttl", 60)}
                for key in ("resource", "table", "key"):
                    if key in spec:
                        item[key] = spec[key]
                runtime.describe(spec, item)
                if "acquire" in spec:
                    item["acquisition"]["grant"] = digest(spec)
                    item["acquisition"]["allowed"] = allowed and acquisition.get(name) == digest(spec)
                self.items[name] = item
                if allowed and item.get("acquisition", {}).get("allowed", True):
                    sources[name] = spec
            except (KeyError, TypeError, ValueError, OSError, RecursionError, RuntimeError) as error:
                self.items[name] = {"error": str(error)}

        # Remember revoked names across restarts so missing connector inputs
        # retire only their own projections. Never revive a removed grant.
        with self.db:
            for name, definition in acquisition.items():
                if not self.items.get(name, {}).get("acquisition", {}).get("allowed"):
                    self.db.execute("DELETE FROM acquisition WHERE name=? AND definition=?", (name, definition))
            for name, fingerprint in grants.items():
                if fingerprint and not self.items.get(name, {}).get("allowed"):
                    self.db.execute("UPDATE grants SET fingerprint='' WHERE name=? AND fingerprint=?",
                                    (name, fingerprint))
            self.db.executemany("INSERT OR IGNORE INTO grants VALUES (?, '')",
                                ((name,) for name in self.items.keys() - grants.keys()))
        return (grants.keys() | self.items.keys()) - sources.keys()

    def authorize_acquisition(self, name, grant, allowed):
        item = self.items.get(name, {})
        policy = item.get("acquisition", {})
        if not grant or not item.get("allowed") or policy.get("grant") != grant:
            raise ValueError("Review the current source and its model before authorizing acquisition")
        with self.db:
            self.db.execute("DELETE FROM acquisition WHERE name=?", (name,))
            if allowed:
                self.db.execute("INSERT INTO acquisition VALUES (?, ?)", (name, grant))

    def grant(self, name, fingerprint, allowed):
        item = self.items.get(name)
        if not item or not fingerprint or fingerprint != item.get("fingerprint"):
            raise ValueError("Manifest changed. Review the new source before granting access.")
        with self.db:
            if not allowed:
                self.db.execute("DELETE FROM acquisition WHERE name=?", (name,))
            self.db.execute("INSERT OR REPLACE INTO grants VALUES (?, ?)",
                            (name, fingerprint if allowed else ""))


def credentials(url):
    # Only the trusted host maps an exact URL to an environment variable.
    # The manifest cannot name an environment variable or supply headers.
    bindings = os.environ.get("STUDIO_BINDINGS")
    if not bindings:
        return {}
    try:
        name = json.loads(Path(bindings).read_text(encoding="utf-8")).get(url)
        if name is None:
            return {}
        token = os.environ[name]
        if not token or not token.isascii() or any(ord(c) < 33 for c in token):
            raise ValueError
        return {"Authorization": "Bearer " + token}
    except (AttributeError, KeyError, ValueError, TypeError, OSError):
        raise ValueError("Check the host's credential binding") from None


def resource(spec, batch):
    url = endpoint(spec["url"])
    headers = {"Accept": "application/json, text/event-stream", "Content-Type": "application/json",
               **credentials(url)}
    opener = build_opener(NoRedirect)

    def send(method, params, number=None):
        message = {"jsonrpc": "2.0", "method": method, "params": params}
        if number is not None:
            message["id"] = number
        batch.requests += 1
        try:
            response = opener.open(Request(url, data=json.dumps(message).encode(), headers=headers), timeout=8)
        except HTTPError as error:
            with error:
                batch.retry_after = retry_seconds(error.headers.get("Retry-After"))
                raise ValueError(f"MCP HTTP {error.code}") from None
        with response:
            raw = response.read(MAX_BYTES + 1)
            batch.received += len(raw)
            if len(raw) > MAX_BYTES:
                raise ValueError("MCP reply exceeds 1 MiB")
            if number is None:
                if response.status != 202:
                    raise ValueError("Expected MCP notification acknowledgement")
                return
            if response.headers.get_content_type() != "application/json":
                raise ValueError("Use an MCP server supporting JSON responses")
            body = json.loads(raw)
            if (not isinstance(body, dict) or body.get("jsonrpc") != "2.0" or body.get("id") != number
                    or not isinstance(body.get("result"), dict)):
                raise ValueError(f"MCP {method} failed")
            session = response.headers.get("Mcp-Session-Id")
            if method == "initialize" and session:
                headers["Mcp-Session-Id"] = session
            return body["result"]

    hello = send("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                "clientInfo": {"name": "studio", "version": "1"}}, 1)
    if hello.get("protocolVersion") != PROTOCOL or "resources" not in hello.get("capabilities", {}):
        raise ValueError("Server must support MCP resources and protocol " + PROTOCOL)
    headers["MCP-Protocol-Version"] = PROTOCOL
    send("notifications/initialized", {})
    parts = send("resources/read", {"uri": spec["resource"]}, 2)["contents"]
    if (not isinstance(parts, list) or len(parts) != 1 or not isinstance(parts[0], dict)
            or parts[0].get("uri") != spec["resource"]):
        raise ValueError("Expected one matching MCP text resource")
    return json.loads(parts[0]["text"])


class Table(HTMLParser):
    def __init__(self, number):
        super().__init__()
        self.remaining = number
        self.rows = []
        self.row = self.cell = None

    def handle_starttag(self, tag, attrs):
        if tag == "table":
            self.remaining -= 1
        elif self.remaining == 0:
            if tag == "tr":
                self.row = []
            elif tag in ("th", "td") and self.row is not None:
                self.cell = []

    def handle_data(self, text):
        if self.cell is not None:
            self.cell.append(text)

    def handle_endtag(self, tag):
        if self.remaining != 0:
            return
        if tag in ("th", "td") and self.cell is not None and self.row is not None:
            self.row.append(" ".join("".join(self.cell).split()))
            self.cell = None
        elif tag == "tr" and self.row:
            self.rows.append(self.row)
            self.row = None
        elif tag == "table":
            self.remaining = -1


def table_rows(html, number, fields):
    parser = Table(number)
    parser.feed(html)
    parser.close()
    if not parser.rows:
        raise ValueError("No table found. Check the page and table number.")
    header, *rows = parser.rows
    if len(set(header)) != len(header) or not set(fields).issubset(header):
        raise ValueError("Missing or duplicate table headings")
    if any(len(row) != len(header) for row in rows):
        raise ValueError("Inconsistent table width")
    return [dict(zip(header, row)) for row in rows]
