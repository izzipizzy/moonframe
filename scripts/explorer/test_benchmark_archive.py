"""Exercise the archive using the real recorded traces and an isolated extraction."""

import csv
import hashlib
import io
import json
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import unittest
from zipfile import ZipFile

from authoring import report as files_authoring
from benchmark_archive import HERE, ROOT, TABLES, tables


class BenchmarkArchive(unittest.TestCase):
    def test_inspection_delta_pairs_the_same_keystroke(self):
        exported = tables()[TABLES / "comparisons.csv"]
        rows = {r["host"]: r for r in csv.DictReader(io.StringIO(exported))
                if r["study"] == "palette-inspection" and r["condition"] == "picking-minus-off"}
        for host in ("gpui", "rune"):
            pairs = {}
            with (ROOT / rows[host]["source"]).open() as source:
                for r in csv.DictReader(source):
                    if int(r["pair"]) >= 2 and r["event"] != "idle":
                        key = r["pair"], r["cycle"], r["event"]
                        pairs.setdefault(key, {})[r["armed"]] = int(r["ns"])
            deltas = [p["true"] - p["false"] for p in pairs.values()]
            self.assertEqual(len(deltas), int(rows[host]["n"]))
            self.assertEqual(median(deltas), float(rows[host]["center"]))

    def test_picked_proposals_follow_the_same_protocol_on_both_hosts(self):
        raw = (HERE / "raw/live/journey-protocol.jsonl").read_text()
        rows = [json.loads(line) for line in raw.splitlines()]
        transcripts = {}
        for host in ("gpui", "rune"):
            revisions = set()
            transcript = []
            for undo in (False, True):
                session = [row for row in rows if row["host"] == host and row["undo"] is undo]
                schema, status, pick, explanation, offer = [r["reply"] for r in session]
                key = explanation["declared"]["reason_display"]["key"]
                method = schema[key]["method"]
                self.assertEqual(schema[key]["mode"], "undo" if undo else "apply")
                self.assertEqual([r["request"]["method"] for r in session],
                                 ["describe", "status", "picked", "explain", method])
                revision = status["revision"]
                self.assertTrue(revision and status["current"] and pick["item"]["disabled"])
                self.assertNotIn(revision, revisions)
                revisions.add(revision)
                self.assertEqual(pick["revision"], revision)
                for request in (session[3]["request"], session[4]["request"]):
                    self.assertEqual(request["revision"], revision)
                    self.assertEqual(request["owner"], pick["owner"])
                    for field in ("action", "id"):
                        self.assertEqual(request[field], pick["item"][field])
                self.assertEqual(offer, {"proposed": True})
                payload = [[r["request"], r["reply"]] for r in session]
                transcript.append(json.dumps(payload, sort_keys=True).replace(revision, "<draw>"))
            transcripts[host] = transcript
        self.assertEqual(transcripts["gpui"], transcripts["rune"])
        for text in ("Save first", "Needs sync", "Run B", "Hors ligne", ".luau"):
            self.assertNotIn(text, raw)

    def test_width_decisions_and_rediscovered_inbox_owners_survive_integration(self):
        for host in ("GPUI", "Rune"):
            lines = (HERE / f"raw/live/scope-{host.lower()}-v1.log").read_text().splitlines()
            bands = [line.split(",") for line in lines if line.startswith("width-band,")]
            self.assertEqual({row[3] for row in bands}, {"true", "false"})
            for _, _, _, changed, first, settled, previous, current in bands:
                self.assertEqual(first, settled)
                self.assertEqual(first, "2" if changed == "true" else "1")
                self.assertEqual(previous != current, changed == "true")
            for arm in files_authoring.ARMS:
                prefix = f"inbox_native,{host},{arm},"
                edits = [line.split(",", 6) for line in lines if line.startswith(prefix)]
                firsts = {row[3]: json.JSONDecoder().raw_decode(row[6])[0]
                          for row in edits if row[4] == "first"}
                for phase, left, right in (("Applied", "Unsent draft", "Unsent draft"),
                                           ("Undone", "Draft: Newer left", "Draft: Private right")):
                    self.assertEqual(firsts[phase], [[left, "You: On my way"], ["Bring lunch", right]])

    def test_first_and_settled_labels_follow_their_width_contracts(self):
        requests = [239, 240, 241, 239, 241]
        for host in ("gpui", "rune"):
            path = HERE / f"raw/live/joined-final-{host}-v1.log"
            frames = [line.split(",") for line in path.read_text().splitlines()
                      if line.startswith("files-frame,")]
            for phase in ("first", "settled"):
                rows = [row for row in frames if row[2] == phase]
                self.assertEqual([int(row[3]) for row in rows], requests * 2)
                measured = [241, *requests[:-1]] if phase == "first" else requests
                self.assertEqual([row[-1] for row in rows],
                                 [str(w >= 240).lower() for w in requests + measured])

    def test_shared_inbox_draws_match_the_submissions_and_preserve_newer_input(self):
        base = (HERE / "authoring/inbox-starter.luau").read_bytes()
        record = json.loads((HERE / "raw/authoring/inbox-attempts-v1.json").read_text())
        self.assertEqual(hashlib.sha256(base).hexdigest(), record["base_sha256"])
        self.assertEqual(record["ordinary"]["starter_sha256"], record["base_sha256"])
        for arm in files_authoring.ARMS:
            self.assertNotEqual(record[arm]["starter_sha256"], record[arm]["candidate_sha256"])
            for host in ("GPUI", "Rune"):
                path = HERE / f"raw/live/inbox-native-{host.lower()}-v1.log"
                frames = [line.split(",", 6) for line in path.read_text().splitlines()
                          if line.startswith(f"inbox_native,{host},{arm},")]
                self.assertEqual([(f[3], f[4]) for f in frames], [
                    ("Initial", "settled"), ("Applied", "first"), ("Applied", "settled"),
                    ("Newer", "settled"), ("Undone", "first"), ("Undone", "settled"),
                ])
                for frame in frames:
                    left, right = json.JSONDecoder().raw_decode(frame[6])[0]
                    self.assertEqual((left[1], right[0]), ("You: On my way", "Bring lunch"))
                    if frame[3] in ("Applied", "Newer"):
                        self.assertEqual((left[0], right[1]), ("Unsent draft", "Unsent draft"))
                    else:
                        text = "Private left" if frame[3] == "Initial" else "Newer left"
                        self.assertEqual((left[0], right[1]), (f"Draft: {text}", "Draft: Private right"))

    def test_independent_edits_reached_both_hosts_and_undo_kept_newer_input(self):
        folder = HERE / "raw/authoring"
        record = json.loads((folder / "files-attempts-v1.json").read_text())

        def samples(host, kind, arm, run):
            with (folder / f"files-{host}-{kind}-v1.csv").open() as data:
                return [r for r in csv.DictReader(data) if (r["arm"], r["run"]) == (arm, run)]

        for arm in files_authoring.ARMS:
            self.assertEqual(record["attempts"][arm]["result"]["behavior"], "pass")
            for run in ("A", "B"):
                gpui = samples("gpui", "frames", arm, run)
                rune = samples("rune", "frames", arm, run)
                self.assertEqual(gpui[0]["phase"], "unscrolled")
                self.assertEqual([r["size_present"] for r in gpui[1:]], [r["active"] for r in rune])
                for host in ("gpui", "rune"):
                    times = samples(host, "times", arm, run)
                    self.assertEqual([r["phase"] for r in times], ["apply", "undo"])
                for t in samples("gpui", "times", arm, run):
                    first = next(r for r in gpui if r["phase"] == t["phase"])
                    self.assertEqual(int(first["frame"]), int(t["before"]) + 1)
                for r in gpui:
                    if r["phase"] in ("newer", "undo"):
                        self.assertEqual(r["cursor"], "2")
                        self.assertEqual(float(gpui[0]["name_y_pt"]) - float(r["name_y_pt"]), 16)
                for r in rune:
                    if r["phase"] in ("newer", "undo-first", "undo-settled"):
                        self.assertEqual((r["cursor_on_main"], r["scroll_y_pt"]), ("true", "16"))
                    if r["phase"].endswith("-settled"):
                        self.assertEqual(r["exiting"], "false")
                        visible = r["phase"] == "undo-settled" or float(r["requested_pt"]) >= 240
                        self.assertEqual(r["active"], str(visible).lower())

    def test_files_pairs_match_the_standalone_report(self):
        record = json.loads((HERE / "raw/authoring/files-size-v1.json").read_text())
        report = files_authoring.summary(record)
        exported = tables()[TABLES / "comparisons.csv"]
        rows = {(r["metric"], r["condition"]): r for r in csv.DictReader(io.StringIO(exported))
                if r["study"] == "files-controls"}
        for metric, key in (("reload", "reload_us"), ("width_messages_total", "width_sequence_us")):
            for arm in files_authoring.ARMS:
                row = rows[metric, arm]
                self.assertEqual(int(row["n"]), report["pairs"])
                self.assertEqual(float(row["center"]) / 1000, report[key][arm]["median"])
                self.assertEqual(float(row["p95"]) / 1000, report[key][arm]["p95"])
            delta = rows[metric, "declarative-minus-ordinary"]
            self.assertEqual(float(delta["center"]) / 1000, report[key]["paired_median_delta"])

    def test_all_distributions_have_sources_and_consistent_order_statistics(self):
        files = tables()
        seen = set()
        for row in csv.DictReader(io.StringIO(files[TABLES / "comparisons.csv"])):
            key = tuple(row[k] for k in ("study", "scope", "host", "condition", "metric"))
            self.assertNotIn(key, seen)
            seen.add(key)
            self.assertTrue((ROOT / row["source"]).is_file(), key)
            self.assertIn(row["unit"], ("ms", "us", "ns", "count"))
            self.assertGreater(int(row["n"]), 0, key)
            stats = [float(row[k]) for k in ("min", "center", "p95", "max")]
            self.assertEqual(stats, sorted(stats), key)

    def test_round_trip_and_detect_changed_recording(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            tool = (HERE / "benchmark_archive.py").relative_to(ROOT)
            cmd = [sys.executable, "-B", str(tool)]
            archive = dest / "snapshot.zip"
            subprocess.run([*cmd, "--bundle", archive], cwd=ROOT, check=True, capture_output=True)
            with ZipFile(archive) as snap:
                snap.extractall(dest)
                for line in snap.read("SHA256SUMS").decode().splitlines():
                    expected, name = line.split("  ", 1)
                    self.assertEqual(hashlib.sha256((dest / name).read_bytes()).hexdigest(), expected)
            subprocess.run(cmd, cwd=dest, check=True, capture_output=True)
            original = archive.read_bytes()
            retry = subprocess.run([*cmd, "--bundle", archive], cwd=dest, capture_output=True)
            self.assertNotEqual(retry.returncode, 0)
            self.assertEqual(original, archive.read_bytes())

            evidence = dest / "scripts/explorer/raw/live/shell-reload-pilot.csv"
            evidence.write_bytes(evidence.read_bytes() + b"\n")
            for extra in ([], ["--write"]):
                result = subprocess.run([*cmd, *extra], cwd=dest, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("evidence", result.stderr)


if __name__ == "__main__":
    unittest.main()
