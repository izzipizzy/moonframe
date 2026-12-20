"""Replay every scheduled click, including the pilot, through the original clocks."""
from collections import Counter
from hashlib import sha256
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from prepare import KIT, RAW, offset_ns, payload

sys.path.insert(0, str(KIT / "reader-display"))
from report import BATCHES, HEADER, records, table, timeline


def schedule(event):
    num, den = event["ready"][:2]
    for i in range(3, len(event["clicks"])):
        previous = event["clicks"][i-1][0][4]
        post = event["clicks"][i][0][2]
        nanos = offset_ns(event["launch"], i+1)
        if (post-previous)*num < nanos*den:
            raise ValueError("early post")
        yield (nanos, ((post-previous)*num - nanos*den)/(1000*den))


def collect(directory, batch):
    for event in records(directory, batch):
        rows, _ = timeline(event)
        for row in rows[:4]:
            yield [*row, "", ""]
        for row, info in zip(rows[4:], schedule(event), strict=True):
            yield [*row, *info]


def samples(directory):
    rows = [row for name in ("first", "second") for row in collect(directory, name)]
    return table(HEADER + " target_ns overshoot_us", rows)


class ScheduledClicks(unittest.TestCase):
    def test_rebuild(self):
        self.assertEqual((RAW / "samples.csv").read_text(), samples(RAW))
        for name in BATCHES:
            rows = list(collect(RAW, name))
            log = (RAW / (name + ".log")).read_text()
            digest = sha256((RAW / (name + ".jsonl")).read_bytes()).hexdigest()
            self.assertIn(digest, log)
            # Three observations per selection, arm and offset in every window.
            cells = Counter((r[0], r[1], r[3], r[4], r[-2]) for r in rows if r[-2])
            self.assertEqual(set(cells.values()), {3})

    def test_payload(self):
        self.assertEqual((RAW / "payload.sha256").read_bytes(), payload())
        for name in ("deploy", "finish"):
            log = (RAW / (name+".log")).read_text()
            for entry in payload().decode().splitlines():
                self.assertIn(entry.split("  ")[1]+": OK", log)
        for op in ("restored", "suspended", "released"):
            self.assertIn(op, log)

    def test_reject_early_post(self):
        event = records(RAW, "first")[0]
        event["clicks"][3][0][2] = event["clicks"][2][0][4] + 1
        with self.assertRaisesRegex(ValueError, "early post"):
            list(schedule(event))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    if sys.argv[1:2] == ["--batch"]:
        print(len(list(collect(Path(sys.argv[2]), sys.argv[3]))), "verified draws")
    elif sys.argv[1:2] == ["--csv"]:
        print(samples(Path(sys.argv[2])), end="")
    else:
        unittest.main()
