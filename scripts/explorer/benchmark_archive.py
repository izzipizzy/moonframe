"""Rebuild comparison tables, check evidence and optionally freeze an offline copy."""

import argparse
import hashlib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from archive_replay import replay, verify_inputs
from comparisons import HERE, ROOT, comparisons, headless_data, peer_clicks
from reader_timing import spacing
from serial_service import service_table

TABLES = HERE / "tables"
HASHES = TABLES / "evidence.sha256"
COMPARISONS = TABLES / "comparisons.csv"
DATA = {".csv", ".diff", ".gz", ".json", ".jsonl", ".log", ".sha256", ".svg", ".txt"}


PATCH_STUDIES = {
    # keep-sorted start
    "binding-suite",
    "binding-window",
    "button-interrupt",
    "custom-press",
    "drain-async",
    "drain-control",
    "drain-identity",
    "drain-stream",
    "drain-window",
    "focus-policy",
    "gesture-bindings",
    "input-drain",
    "listener-press",
    "native-boundaries",
    "native-geometry",
    "overlap-press",
    "press-focus",
    "reader-alternate",
    "reader-display",
    "reader-hosts",
    "reader-paired",
    "reader-replay",
    "replay-stages",
    "visible-press",
    # keep-sorted end
}


def is_evidence(path):
    if path == HERE / "raw/reader-present/detached.trace":
        return True
    if path.suffix == ".patch":
        return HERE / "raw" in path.parents or (
            path.parent.parent == HERE and path.parent.name in PATCH_STUDIES
        )
    # Only include screenshots deliberately selected for publication.
    return (path.suffix in DATA or path.name == "SHA256SUMS"
            or (path.suffix == ".png" and HERE / "figures" in path.parents))


def samples():
    return sorted(
        path for path in HERE.rglob("*")
        if path.is_file() and is_evidence(path) and TABLES not in path.parents
    )


def digest(data):
    return hashlib.sha256(data).hexdigest()


def checksum(data, name):
    return f"{digest(data)}  {name}\n"


def tables():
    exports = headless_data()
    exports["desktop-peer"] = peer_clicks()
    exports["reader-spacing"] = spacing()
    exports["serial-service"] = service_table()
    result = {TABLES / f"{name}.csv": text for name, text in exports.items()}
    result[HASHES] = "".join(
        checksum(path.read_bytes(), path.relative_to(ROOT)) for path in samples()
    )
    result[HASHES] += "".join(
        checksum(data.encode(), path.relative_to(ROOT))
        for path, data in sorted(result.items()) if path != HASHES
    )
    result[COMPARISONS] = comparisons(exports)
    return result


def check_or_write(files, write):
    if write:
        TABLES.mkdir(exist_ok=True)
        # The comparison table grows with each study, so its whole-file
        # digest cannot be sealed. Preserve each published row instead.
        for source in (HASHES, COMPARISONS):
            if source.exists():
                current = set(files[source].splitlines())
                for entry in source.read_text().splitlines():
                    if entry not in current:
                        raise ValueError(f"missing or changed evidence in {source.name}: {entry}")
        for path, data in files.items():
            if not path.exists() or path.read_bytes() != data.encode():
                path.write_bytes(data.encode())
    for path, data in files.items():
        if not path.is_file() or path.read_bytes() != data.encode():
            raise ValueError(f"archive mismatch: {path.relative_to(ROOT)}")


def bundle(destination):
    # Bundle this measurement kit and the study notes. Exclude build products,
    # unrecognized extensions, other product plans and local Python caches.
    code = {".luau", ".m", ".md", ".patch", ".py", ".rs", ".sh", ".swift", ".toml"}
    other = {"commonplace", "cutaway", "diagrams", "matinee", "riptide", "tailor"}
    files = [p for p in HERE.rglob("*") if p.is_file() and (
        is_evidence(p) or p.suffix in code or p.name in {"clang", "isolated-rustc", ".gitattributes"}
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
    parser.add_argument("--replay", action="store_true",
                        help="run offline study checks and compare regenerated SVGs")
    args = parser.parse_args()
    if args.replay:
        # Building the comparison table already runs individual study reports.
        verify_inputs()
    files = tables()
    check_or_write(files, args.write)
    print(f"Verified {len(files[HASHES].splitlines())} evidence files and "
          f"{len(files[COMPARISONS].splitlines()) - 1} distributions")
    if args.replay:
        replay()
    if args.bundle:
        bundle(args.bundle)


if __name__ == "__main__":
    main()
