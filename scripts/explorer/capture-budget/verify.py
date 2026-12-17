"""Collect or replay the two-host comparison plus the isolated core split."""
import argparse
from pathlib import Path
from study import DIR, record, split, verify


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, default=DIR)
    parser.add_argument("--snapshot", action="store_true")
    parser.add_argument("--record", type=Path, nargs=2, metavar=("OLD", "NEW"))
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("assertions required")
    if args.record:
        record(args.directory, *args.record)
    results = verify(args.directory, args.snapshot)
    results["core.csv"] = split((args.directory / "core.log").read_text())
    for name, data in results.items():
        file = args.directory / name
        if args.record:
            with file.open("x") as out:
                out.write(data)
        else:
            assert file.read_text() == data
        print(name, len(data.splitlines()) - 1, "rows verified")


if __name__ == "__main__":
    main()
