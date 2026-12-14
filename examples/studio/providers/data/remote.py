"""Bounded HTTPS snapshots and a single-response cursor contract."""

import json
import time
from email.utils import parsedate_to_datetime
from urllib.error import HTTPError
from urllib.parse import parse_qsl, urlencode, urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

MAX_BYTES = 1_048_576


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def retry_seconds(value):
    if not value:
        return 0
    try:
        if value.isdigit():
            seconds = int(value)
        else:
            seconds = int(parsedate_to_datetime(value).timestamp() - time.time()) + 1
        return min(86400, max(0, seconds))
    except (ValueError, TypeError, OverflowError, OSError):
        return 0


def download(spec, checkpoint, batch, auth=None):
    url = spec["url"]
    parts = urlsplit(url)
    if parts.scheme != "https" or not parts.hostname or parts.username is not None or parts.fragment:
        raise ValueError("Expected an HTTPS URL without credentials or fragment")
    cursor = checkpoint.get("cursor")
    html = spec.get("kind") == "browser"
    headers = {"Accept": "text/html" if html else "application/json", **(auth or {})}
    if "delta" in spec:
        param = spec["delta"]["param"]
        if any(name == param for name, _ in parse_qsl(parts.query, keep_blank_values=True)):
            raise ValueError("Cursor parameter already present in URL")
        if cursor:
            url += ("&" if parts.query else "?") + urlencode({param: cursor})
            batch.mode = "delta"
    elif checkpoint.get("etag"):
        headers["If-None-Match"] = checkpoint["etag"]
    elif checkpoint.get("modified"):
        headers["If-Modified-Since"] = checkpoint["modified"]

    request = Request(url, headers=headers)
    batch.requests += 1
    try:
        response = build_opener(NoRedirect).open(request, timeout=8)
    except HTTPError as error:
        with error:
            if error.code == 304 and ("If-None-Match" in headers or "If-Modified-Since" in headers):
                batch.mode = "unchanged"
                batch.etag = error.headers.get("ETag", "")
                batch.modified = error.headers.get("Last-Modified", "")
                return None
            if error.code == 410 and batch.mode == "delta":
                # The old snapshot remains valid until its replacement commits.
                batch.mode = "snapshot"
                return download(spec, {}, batch, auth)
            batch.retry_after = retry_seconds(error.headers.get("Retry-After"))
            raise ValueError(f"HTTP {error.code}") from None

    with response:
        if response.status != 200:
            raise ValueError(f"Expected a complete response, got HTTP {response.status}")
        raw = response.read(MAX_BYTES + 1)
        batch.received += len(raw)
        if len(raw) > MAX_BYTES:
            raise ValueError("Source exceeds 1 MiB")
        length = response.headers.get("Content-Length")
        if length is not None and len(raw) != int(length):
            raise ValueError("Incomplete HTTP body")
        batch.etag = response.headers.get("ETag", "")
        batch.modified = response.headers.get("Last-Modified", "")
        if html:
            return raw.decode("utf-8-sig")
        body = json.loads(raw.decode("utf-8-sig"))

    if "delta" in spec:
        delta = spec["delta"]
        batch.cursor = body[delta["next"]]
        if not isinstance(batch.cursor, str) or not 1 <= len(batch.cursor) <= 2048:
            raise ValueError("Expected a nonempty cursor")
        if batch.mode == "delta":
            batch.removed = body[delta["deleted"]]
            if not isinstance(batch.removed, list):
                raise ValueError("Expected an array of deleted identities")
    return body
