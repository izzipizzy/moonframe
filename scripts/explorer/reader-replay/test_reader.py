"""Offline corruption and archive regressions for the measured reader."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from repeat import report
from verify_reader import DIR, HERE, FIELDS, load, regenerate


class Reader(unittest.TestCase):
    def test_tables(self):
        for name, text in regenerate(*load()).items():
            self.assertEqual((DIR / name).read_text(), text)

    def test_outcomes(self):
        for token in ("review stale 1", "review error wrong review id", "review loaded applied",
                      "review loaded original", "complete_ns=", "maximum resident set size"):
            for index in (0, 8):
                with self.subTest(token=token, index=index):
                    header, events, inputs = load()
                    self.assertIn(token, events[index]["output"])
                    events[index]["output"] = events[index]["output"].replace(token, "missing", 1)
                    with self.assertRaises((AssertionError, ValueError)):
                        regenerate(header, events, inputs)

    def test_fail_closed(self):
        for case in ("order", "arm", "probe", "before", "after", "patch", "clock", "clean", "thread"):
            with self.subTest(case=case):
                header, events, inputs = load()
                if case == "order":
                    events.reverse()
                elif case == "arm":
                    events[0]["binary"] = events[1]["binary"]
                elif case == "clock":
                    events[0]["output"] = events[0]["output"].replace("[", "[0, ", 1)
                elif case == "clean":
                    events[8]["output"] += "draw_stage"
                elif case == "thread":
                    events[1]["output"] = events[1]["output"].replace("ThreadId(", "ThreadId(9", 1)
                else:
                    key = {"probe": "candidate/probe/" + FIELDS, "before": "baseline/" + FIELDS,
                           "after": "candidate/" + FIELDS, "patch": "candidate.patch"}[case]
                    inputs[key] += "x"
                with self.assertRaises((AssertionError, ValueError)):
                    regenerate(header, events, inputs)

    def test_repeat(self):
        header, _, _ = load()
        events = [json.loads(line) for line in (DIR / "repeat.jsonl").read_text().splitlines()]
        for name, text in report(header, events).items():
            self.assertEqual((DIR / name).read_text(), text)
        with self.assertRaises(ValueError):
            report(header, events[:-1])
        for key, value in [("binary", header["binaries"]["baseline"]), ("run", 2),
                           ("profile", "profile"), ("output", events[0]["output"].replace(
                               "review loaded original", "unverified"))]:
            with self.subTest(key=key), self.assertRaises(AssertionError):
                report(header, [{**events[0], key: value}] + events[1:])

    def test_extracted(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root / "kit.zip", "w") as z:
                for directory in (HERE, DIR, HERE.parent / "replay-stages", HERE.parent / "review-scale"):
                    for path in directory.iterdir():
                        if path.is_file():
                            z.write(path, path.relative_to(HERE.parent))
            with ZipFile(root / "kit.zip") as z:
                z.extractall(root)
            for script in ("verify_reader.py", "repeat.py"):
                subprocess.run([sys.executable, "-IB", "reader-replay/" + script], cwd=root,
                               check=True, timeout=20)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
