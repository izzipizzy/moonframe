"""Run against actual submissions, including deliberate corruption in temporary copies."""
import csv
import gzip
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, check_manifest, guest_control, regenerate
from timing import parse
from capture import check_views


class Hardware(unittest.TestCase):
    def test_replay(self):
        check_manifest(RAW)
        generated = regenerate(RAW)
        for name, expected in generated.items():
            self.assertEqual((RAW/name).read_bytes(), expected.encode())
        draws = list(csv.DictReader(io.StringIO(generated["drawables.csv"])))
        self.assertEqual(len(draws), 24 + 4*(24+3))
        self.assertEqual(sum(bool(r["deadline_ns"]) for r in draws), 12)
        for row in draws:
            self.assertEqual(row["presented_ns"], "0")
            self.assertEqual(row["status"], "zero")
            self.assertFalse(row["commit_to_present_us"])
        guests = list(csv.DictReader(io.StringIO(generated["guest.csv"])))
        self.assertEqual(len(guests), 48)
        self.assertEqual(sum(int(r["missing"]) for r in guests), 8)
        self.assertEqual(sum(int(r["positive"]) for r in guests), 0)

    def test_existing_guest_rejects_display_label(self):
        data = gzip.decompress((RAW/"reader-submit-first.jsonl.gz").read_bytes())
        tested = set()
        for trial in map(json.loads, data.splitlines()):
            if trial["host"] in tested:
                continue
            guest_control("reader-submit", trial)
            shown = next(e for e in trial["metal"] if e[0] == "shown")
            num, den = trial["ready"][:2]
            shown[4] = trial["visible"]*num//(den*1000)
            with self.assertRaises(AssertionError):
                guest_control("reader-submit", trial)
            tested.add(trial["host"])
        self.assertEqual(tested, {"gpui", "rune"})

    def test_keep_zero_separate_from_missing(self):
        raw = (RAW/"first-link.log").read_text()
        filtered = "".join(s for s in raw.splitlines(True) if not s.startswith("hardware shown 1 "))
        rows, _, _, summary = parse("first-link", filtered)
        self.assertEqual(rows[0][5:8], ["", "", "missing"])
        self.assertEqual(rows[1][6:8], [0, "zero"])
        self.assertEqual(summary[0][-3:], [2,1,0])

    def test_bad_clock_and_identity(self):
        text = (RAW/"second-link.log").read_text()
        for key, index, value in [("acquire",4,999), ("request",4,888), ("shown",4,999),
                                  ("shown",5,1), ("commit",3,1), ("complete",4,5),
                                  ("refresh",5,1), ("target",4,1), ("calibrate",4,0),
                                  ("detached",4,1), ("clock",5,0)]:
            with self.subTest(key=key,index=index):
                line = next(s for s in text.splitlines() if s.startswith("hardware "+key+" "))
                parts = line.split()
                parts[index] = str(value)
                with self.assertRaises(AssertionError):
                    parse("second-link", text.replace(line, " ".join(parts),1))
        with self.assertRaises(AssertionError):
            parse("second-link", text+text)

    def test_both_real_fixture_receipts(self):
        data = gzip.decompress((RAW/"reader-submit-first.jsonl.gz").read_bytes())
        hosts = set()
        for event in map(json.loads, data.splitlines()):
            if event["first"] == "B":
                lines = ["checked_view "+" ".join(map(str,row)) for row in event["initial"]]
                check_views(lines)
                with self.assertRaises(AssertionError):
                    check_views(lines[:-1])
                with self.assertRaises(AssertionError):
                    check_views([lines[0],lines[1].replace("1397 ", "1396 ")])
                hosts.add(event["host"])
        self.assertEqual(hosts, {"gpui", "rune"})

    def test_direct_and_scheduled(self):
        for mode in ("direct", "manual"):
            name = "smoke-"+mode
            lines = (RAW/(name+".log")).read_text().splitlines()
            self.assertEqual(sum(s.startswith("hardware request ") for s in lines),
                             0 if mode == "direct" else 24)
            self.assertEqual(sum(s.startswith("hardware direct ") for s in lines), 24)
            modified = "\n".join(s for s in lines if not s.startswith("hardware direct 1 "))
            with self.assertRaises(KeyError):
                parse(name, modified)

    def test_archive(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            with zipfile.ZipFile(root/"kit.zip","w") as kit:
                for folder in (HERE, RAW):
                    for path in folder.iterdir():
                        if path.is_file():
                            kit.write(path, path.relative_to(HERE.parent))
            with zipfile.ZipFile(root/"kit.zip") as kit:
                kit.extractall(root)
            command = [sys.executable, "-IB", "reader-hardware/report.py"]
            subprocess.run(command,cwd=root,check=True,capture_output=True,timeout=15)
            # Verify reconstructed tables independently of the outer digest check.
            directory = root/"raw/reader-hardware"
            for name in regenerate(directory):
                with self.subTest(name=name):
                    file = directory/name
                    original = file.read_bytes()
                    file.write_bytes(original[:-1])
                    self.assertNotEqual(regenerate(directory)[name].encode(),file.read_bytes())
                    result = subprocess.run(command,cwd=root,capture_output=True,timeout=15)
                    self.assertNotEqual(result.returncode,0)
                    file.write_bytes(original)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
