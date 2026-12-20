"""Run the trusted palette fixture to completion, then replay its receipts."""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def execute(binary, args, data=b""):
    with tempfile.TemporaryDirectory() as directory:
        with subprocess.Popen(
            [binary, *args],
            cwd=directory,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        ) as child:
            stdout, stderr = child.communicate(data)
            return child.pid, child.returncode, stdout, stderr


def main(binary):
    approve = "--trusted-fixture"
    origin, status, receipts, errors = execute(binary, [approve, "capture"])
    require(status == 0 and not errors, "origin failed")
    rows = receipts.splitlines(keepends=True)
    expected = [
        f"{width} {theme} {locale} sends={enabled}"
        for width in (360, 640)
        for theme in ("light", "dark")
        for locale in ("en-US", "fr")
        for enabled in (0, 1)
    ]
    require(len(rows) == len(expected), "incomplete fixture")
    pattern = rb"mfpr1\.[0-9a-f]{16}\.[0-9a-f]{64}\.[0-9a-f]{64}\n"
    require(all(re.fullmatch(pattern, row) for row in rows), "non-receipt output")
    require(len({row.split(b".")[2] for row in rows}) == len(rows), "inputs not distinct")

    # communicate() and the context manager reaped the origin before this launch.
    replay, status, output, errors = execute(binary, [approve, "replay"], receipts)
    require(replay != origin and status == 0 and not errors, "replay failed")
    require(output.decode().splitlines() == expected, "intercepted effects differ")

    def change(field):
        parts = rows[0].split(b".")
        value = parts[field]
        parts[field] = (b"1" if value.startswith(b"0") else b"0") + value[1:]
        return b".".join(parts) + b"".join(rows[1:])

    rejected = {}
    for case, args, data, code in [
        ("no_opt_in", ["capture"], b"", "denied"),
        ("client_path", [approve, "replay", "main.luau"], receipts, "denied"),
        ("code", [approve, "replay"], b"return component {}", "unsupported"),
        ("oversize", [approve, "replay"], b"x" * 4097, "limit"),
        ("version", [approve, "replay"], change(0), "unsupported"),
        ("revision", [approve, "replay"], change(1), "replay"),
        ("pin", [approve, "replay"], change(2), "stale"),
        ("tree", [approve, "replay"], change(3), "replay"),
        ("other_selection", [approve, "replay"], rows[1] + b"".join(rows[1:]), "stale"),
        ("missing_case", [approve, "replay"], b"".join(rows[:-1]), "missing"),
        ("extra_case", [approve, "replay"], receipts + rows[0], "unsupported"),
    ]:
        _, status, stdout, stderr = execute(binary, args, data)
        require(status == 1 and not stdout and stderr == (code + "\n").encode(), case)
        rejected[case] = code
    print(json.dumps({
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "origin_pid": origin,
        "replay_pid": replay,
        "receipts": receipts.decode().splitlines(),
        "replayed": output.decode().splitlines(),
        "rejected": rejected,
    }, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
