#!/usr/bin/env python3
"""Fingerprint an explicit, flat, local JPEG fixture outside timed runs.

Read-only. Never log input names or publish individual photo hashes. This
checks distinct encoded files, not unique scenes or successful decoding.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat


def fingerprint(root, expected):
    if expected < 1 or root.is_symlink() or not root.is_dir():
        raise ValueError("expected a local directory and a positive fixture size")
    # Match the lexicographic .jpg/.jpeg traversal in thumbbench.rs. Reject
    # ambiguous extensions instead of silently omitting a portion of the set.
    files = sorted(p for p in root.iterdir() if p.suffix.lower() in (".jpg", ".jpeg"))
    if len(files) != expected:
        raise ValueError(f"expected {expected} JPEG paths, found {len(files)}")
    digests = set()
    ordered = hashlib.sha256()
    size = 0
    for index, path in enumerate(files):
        if path.name.startswith(".") or path.suffix not in (".jpg", ".jpeg"):
            raise ValueError(f"use non-hidden lowercase JPEG extensions (index {index})")
        before = path.lstat()
        if not stat.S_ISREG(before.st_mode):
            raise ValueError(f"not a regular file (index {index})")
        flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_BINARY", 0)
        with os.fdopen(os.open(path, flags), "rb") as file:
            opened = os.fstat(file.fileno())
            if not os.path.samestat(opened, before) or not stat.S_ISREG(opened.st_mode):
                raise ValueError(f"source changed (index {index})")
            header = file.read(3)
            if header != b"\xff\xd8\xff":
                raise ValueError(f"not a JPEG header (index {index})")
            h = hashlib.sha256(header)
            for chunk in iter(lambda: file.read(1024 * 1024), b""):
                h.update(chunk)
            after = os.fstat(file.fileno())
            if (opened.st_mtime_ns, opened.st_size) != (after.st_mtime_ns, after.st_size):
                raise ValueError(f"content changed (index {index})")
        if h.digest() in digests:
            raise ValueError(f"duplicate encoded content (index {index})")
        digests.add(h.digest())
        ordered.update(h.digest())
        size += opened.st_size
    return {"version": 1, "jpeg_paths": len(files), "distinct_bytes": size,
            "ordered_sha256": ordered.hexdigest()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--count", type=int, default=20_000)
    args = parser.parse_args()
    try:
        print(json.dumps(fingerprint(args.directory, args.count), sort_keys=True))
    except OSError as error:
        parser.error(f"fixture read failed (OS error {error.errno})")
    except ValueError as error:
        parser.error(str(error))
