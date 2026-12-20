"""Rebuild each paired launch from the raw Rune observer and Metal receipts."""
import csv
import io
import json
from pathlib import Path
import runpy
import sys

KIT = Path(__file__).resolve().parents[1]
RAW = KIT / "raw/notify"
sys.path.insert(0, str(KIT / "reader-motion"))
motion = runpy.run_path(str(KIT / "reader-motion/verify.py"))
package = runpy.run_path(str(KIT / "notify/stage.py"))


def verify_payload():
    source, expected = motion["manifest"]()
    expected["run.py"] = package["sha"](package["driver"](source.decode()).encode())
    for slot, version in (("gpui", "before"), ("rune", "after")):
        last = (RAW / f"{version}.log").read_text().splitlines()[-1]
        digest, path = last.split("  ")
        assert path.endswith("/" + version)
        expected[slot] = digest
    assert expected["gpui"] != expected["rune"]
    assert (RAW / "payload.sha256").read_text() == "".join(
        f"{digest}  {name}\n" for name, digest in sorted(expected.items()))


def replay():
    verify_payload()
    output = io.StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow("launch,version,speed,first,clicks,linked_warm,between,final,after500,commits".split(","))
    for start, batch in ((1, "first"), (5, "second")):
        events = (json.loads(line) for line in (RAW / f"{batch}.jsonl").read_text().splitlines())
        schedule = [(n, version) for n in range(start, start+4)
                    for version in ("before", "after")[::1 if n % 2 else -1]]
        for event, (launch, version) in zip(events, schedule, strict=True):
            first = "ABBABAAB"[launch-1]
            assert (event["launch"], event["version"], event["first"]) == (launch, version, first)
            assert event["host"] == "rune" and event["tagged"]
            samples = list(motion["analyze"](event, batch))
            assert [s[4] for s in samples] == list(range(3, 28))
            total = sum(kind == "commit" for kind, *_ in event["metal"])
            writer.writerow([launch, version, event["speed"], first, len(event["clicks"]),
                             sum(s[5] for s in samples[1:]), sum(s[7] for s in samples[:-1]),
                             samples[-1][7], samples[-1][8], total])
    return output.getvalue()


if __name__ == "__main__":
    table = replay()
    if sys.argv[1:] == ["--write"]:
        with (RAW / "windows.csv").open("x") as output:
            output.write(table)
    else:
        assert table == (RAW / "windows.csv").read_text()
        print("Verified eight pairs")
