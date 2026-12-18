"""Recheck the archived native journeys, the second app and paired redraw samples."""
import csv
import io
import json
from pathlib import Path
import re
import sys
import unittest

RAW = Path(__file__).resolve().parents[1] / "raw"
VISION = RAW / "vision"


def check(condition, context):
    if not condition:
        raise ValueError(context)


def native(host, lines):
    check(len(lines) == 10, (host, len(lines)))
    prior = None
    for step in range(2):
        undo = ("false", "true")[step]
        discovery, review, state, draw, receipt = lines[5 * step:5 * step + 5]
        prefix, evidence = discovery.split(",layout=")
        lookup = re.fullmatch(rf"vision_discovery,undo={undo},us=(\d+)", prefix)
        layout = json.loads(evidence)
        check(lookup and layout["width"] == 239 and layout["input"] == "prop"
              and layout["feature"] == "file_size" and layout["minimum"] == (240, 220)[step]
              and layout["comparison"] == ("<", ">=")[step] and layout["shown"] is bool(step)
              and layout["line"] > layout["minimum_line"] > 0, discovery)
        stages = re.fullmatch(
            rf"vision_review,undo={undo},prepare_us=(\d+),approval_us=(\d+),written_us=(\d+)", review)
        end = re.fullmatch(rf"vision_draw,{host},undo={undo},settled_us=(\d+)", draw)
        check(stages and end, (review, draw))
        times = tuple(map(int, stages.groups() + end.groups()))
        check(0 < times[0] <= times[1] <= times[2] <= times[3], times)
        check(state == ("vision_state,folders=0,selected=main.rs,size=true",
                        "vision_state,folders=2,selected=docs/notes.txt,size=false")[step], state)
        label, payload = receipt.split(",", 1)
        result = json.loads(payload)
        check(label == "vision_receipt" and result["state"] == "loaded" and result["written"]
              and result["draw"] == "observed" and result["presentation"] == "unsupported"
              and result["loaded_revision"] and result["revision"] != result["loaded_revision"], receipt)
        if prior is None:
            check(result["confirmation"]["intent"] == "Show file sizes from 220 points", result)
        else:
            check(result["proposal"] != prior["proposal"] and "confirmation" not in result
                  and result["revision"] != prior["loaded_revision"], result)
        prior = result
        yield [host, ("apply", "undo")[step], layout["width"], layout["minimum"], lookup[1], *times]


def summary():
    output = io.StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["host", "step", "width_pt", "old_min_pt", "discovery_us",
                     "prepare_us", "approval_us", "written_us", "settled_us"])
    for host in ("GPUI", "Rune"):
        writer.writerows(native(host, (VISION / f"{host}.log").read_text().splitlines()))
    return output.getvalue().encode()


class Vision(unittest.TestCase):
    def test_journeys(self):
        self.assertEqual(summary(), (VISION / "stages.csv").read_bytes())

    def test_lost_work_fails(self):
        lines = (VISION / "Rune.log").read_text().splitlines()
        lines[7] = lines[7].replace("folders=2", "folders=0")
        with self.assertRaises(ValueError):
            list(native("Rune", lines))

    def test_job_card(self):
        path = RAW / "vision-client/job-card.jsonl"
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        self.assertEqual(len(rows), 6)
        for pick, write, load in (rows[:3], rows[3:]):
            receipts = (pick["receipt"], write, load)
            self.assertEqual([r["state"] for r in receipts], ["queued", "written", "loaded"])
            for row in receipts:
                self.assertEqual(row["proposal"], pick["ack"]["proposal"])
                self.assertEqual(row["revision"], pick["picked"]["revision"])
                self.assertEqual(row["draw"], "unobserved")
                self.assertEqual(row["presentation"], "unsupported")
            self.assertTrue(load["loaded_revision"])
        self.assertNotEqual(rows[2]["loaded_revision"], rows[3]["picked"]["revision"])
        self.assertNotEqual(rows[2]["proposal"], rows[5]["proposal"])

    def test_paired_runs(self):
        for name in ("width", "repeat"):
            with (RAW / f"vision-why/{name}.csv").open() as source:
                data = list(csv.DictReader(source))
            expected = [(str(i), arm, str(j)) for i in range(8)
                        for arm in (("after", "before") if i % 2 else ("before", "after"))
                        for j in range(30, 330)]
            self.assertEqual([(r["pair"], r["variant"], r["iteration"]) for r in data], expected)
            self.assertTrue(all(min(int(r["draw_ns"]), int(r["explain_ns"])) > 0 for r in data))


if __name__ == "__main__":
    if sys.argv[1:] == ["--csv"]:
        sys.stdout.buffer.write(summary())
    else:
        unittest.main()
