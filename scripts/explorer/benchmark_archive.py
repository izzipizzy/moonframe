"""Rebuild comparison tables, check evidence and optionally freeze an offline copy."""

import argparse
import hashlib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from comparisons import HERE, ROOT, comparisons, headless_data, peer_clicks

TABLES = HERE / "tables"
HASHES = TABLES / "evidence.sha256"
DATA = {".csv", ".gz", ".json", ".jsonl", ".log", ".sha256", ".txt"}


def samples():
    return sorted(
        path for path in HERE.rglob("*")
        if path.is_file() and path.suffix in DATA and TABLES not in path.parents
    )


def digest(data):
    return hashlib.sha256(data).hexdigest()


def checksum(data, name):
    return f"{digest(data)}  {name}\n"


def tables():
    exports = headless_data()
    exports["desktop-peer"] = peer_clicks()
    result = {TABLES / f"{name}.csv": text for name, text in exports.items()}
    result[HASHES] = "".join(
        checksum(path.read_bytes(), path.relative_to(ROOT)) for path in samples()
    )
    result[HASHES] += "".join(
        checksum(data.encode(), path.relative_to(ROOT))
        for path, data in sorted(result.items()) if path != HASHES
    )
    result[TABLES / "comparisons.csv"] = comparisons(exports)
    return result


def check_or_write(files, write):
    if write:
        TABLES.mkdir(exist_ok=True)
        if HASHES.exists():
            # Retain prior runs, including pilots. Never silently bless a replacement.
            current = set(files[HASHES].splitlines())
            for entry in HASHES.read_text().splitlines():
                if entry not in current:
                    raise ValueError(f"missing or changed evidence: {entry}")
        for path, data in files.items():
            if not path.exists() or path.read_bytes() != data.encode():
                path.write_bytes(data.encode())
    for path, data in files.items():
        if not path.is_file() or path.read_bytes() != data.encode():
            raise ValueError(f"archive mismatch: {path.relative_to(ROOT)}")


def bundle(destination):
    # Bundle this measurement kit and the study notes. Exclude build products,
    # unrecognized extensions, other product plans and local Python caches.
    code = {".luau", ".md", ".patch", ".py", ".rs", ".sh", ".swift", ".toml"}
    other = {"commonplace", "cutaway", "diagrams", "matinee", "riptide", "tailor"}
    files = [p for p in HERE.rglob("*") if p.is_file() and (
        p.suffix in DATA | code or p.name in {"clang", "isolated-rustc", ".gitattributes"}
    )]
    files.extend(p for p in (ROOT / "plans").glob("*.md") if p.stem not in other)
    contents = {}
    for path in sorted(files):
        if path.is_symlink() or path.resolve() != path:
            raise ValueError(f"unexpected link in archive: {path}")
        contents[path.relative_to(ROOT).as_posix()] = path.read_bytes()
    manifest = "".join(checksum(data, name) for name, data in contents.items())
    with ZipFile(destination, "x", compression=ZIP_DEFLATED) as archive:
        for name, data in contents.items():
            archive.writestr(name, data)
        archive.writestr("SHA256SUMS", manifest)
    with ZipFile(destination) as archive:
        if archive.read("SHA256SUMS") != manifest.encode():
            raise ValueError("manifest mismatch")
        for name, data in contents.items():
            if archive.read(name) != data:
                raise ValueError(f"archive mismatch: {name}")
    print(f"Verified {len(contents)} files in {destination}")
    print(f"ZIP SHA-256 {digest(destination.read_bytes())}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="add new recordings and refresh tables")
    parser.add_argument("--bundle", type=Path, help="create a new ZIP without replacing any file")
    args = parser.parse_args()
    files = tables()
    check_or_write(files, args.write)
    print(f"Verified {len(files[HASHES].splitlines())} evidence files and "
          f"{len(files[TABLES / 'comparisons.csv'].splitlines()) - 1} distributions")
    if args.bundle:
        bundle(args.bundle)


if __name__ == "__main__":
    main()
