"""Opt-in local datasets shared by Moonframe apps under one OS account."""

import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path


def _folder():
    return Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "moonframe" / "exchange"


def _path(app, name):
    for part in (app, name):
        if not isinstance(part, str) or not part.isidentifier() or len(part) > 48:
            raise ValueError("Expected an app and dataset identifier")
    return _folder() / f"{app}.{name}.rows"


def publish(app, name, title, fields, rows, identity=()):
    """Publish an atomic snapshot of the named columns only. Call from a worker."""
    path = _path(app, name)
    if (not isinstance(fields, dict) or not 1 <= len(fields) <= 8
            or any(not isinstance(k, str) or not k or v not in ("text", "number", "boolean") for k, v in fields.items())
            or not isinstance(title, str) or not 1 <= len(title) <= 100
            or not isinstance(identity, (list, tuple)) or not set(identity).issubset(fields)
            or len(set(identity)) != len(identity)):
        raise ValueError("Invalid dataset schema")
    header = json.dumps(dict(kind="shared", app=app, dataset=name, title=title,
                             fields=fields, identity=list(identity)), allow_nan=False)
    records = []
    for row in rows:
        if len(records) >= 200:
            raise ValueError("Select at most 200 rows before sharing")
        projection = {key: row.get(key) for key in fields}
        if any(value is not None and not isinstance(value, (str, int, float, bool))
               for value in projection.values()):
            raise ValueError("Only scalar values can be shared")
        records.append(projection)
    body = json.dumps(records, allow_nan=False)
    if len(header) > 4096 or len(body) > 160000:
        raise ValueError("Shared dataset exceeds size limit")
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    handle = tempfile.NamedTemporaryFile(mode="wb", dir=path.parent, delete=False)
    try:
        with handle:
            handle.write((header + "\n" + body).encode("ascii"))
        os.replace(handle.name, path)
    finally:
        Path(handle.name).unlink(missing_ok=True)


def unpublish(app, name):
    _path(app, name).unlink(missing_ok=True)


def _schema(stream, path):
    line = stream.readline(4098)
    if not line.endswith(b"\n"):
        raise ValueError("Missing dataset schema")
    data = json.loads(line)
    if (not isinstance(data, dict) or set(data) != {"kind", "app", "dataset", "title", "fields", "identity"}
            or data["kind"] != "shared" or _path(data["app"], data["dataset"]) != path):
        raise ValueError("Invalid dataset header")
    return data


def discover():
    """Only read the public schema line. No source data or provider commands."""
    for path in sorted(_folder().glob("*.rows"))[:64]:
        try:
            if path.is_file() and not path.is_symlink():
                with path.open("rb") as stream:
                    yield _schema(stream, path)
        except (OSError, TypeError, ValueError, RecursionError):
            continue


def check_schema(spec):
    """Invalidate a grant before using cached rows if the publisher withdrew or changed it."""
    with _open(spec) as stream:
        _check_header(spec, stream)


def _open(spec):
    path = _path(spec["app"], spec["dataset"])
    if path.is_symlink() or not path.is_file():
        raise ValueError("Dataset is no longer shared")
    return path.open("rb")


def _check_header(spec, stream):
    schema = _schema(stream, _path(spec["app"], spec["dataset"]))
    if any(spec.get(k) != v for k, v in schema.items()):
        raise ValueError("Shared schema changed. Review the new definition.")


def read(spec):
    with _open(spec) as stream:
        _check_header(spec, stream)
        body = stream.read(160001)
    if len(body) > 160000:
        raise ValueError("Shared dataset exceeds size limit")
    return json.loads(body)


def transform(source, data):
    """Run one source-only Luau program with bounded input, VM and lifetime."""
    runner = os.environ.get("MOONFRAME_TRANSFORM") or shutil.which("moonframe-transform")
    if not runner or not Path(runner).is_absolute():
        raise ValueError("Install moonframe-transform or set MOONFRAME_TRANSFORM to its absolute path")
    request = json.dumps({"source": source, "input": data}, allow_nan=False).encode()
    if len(request) > 1048576:
        raise ValueError("Connector input exceeds 1 MiB")
    try:
        reply = subprocess.run([runner], input=request, stdout=subprocess.PIPE,
                               stderr=subprocess.DEVNULL, check=True, timeout=3, env={"PATH": os.defpath})
    except (OSError, subprocess.SubprocessError):
        raise ValueError("Luau connector failed or exceeded its sandbox limits") from None
    rows = json.loads(reply.stdout)
    return [] if rows == {} else rows
