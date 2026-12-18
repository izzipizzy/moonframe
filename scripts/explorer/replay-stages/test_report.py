"""Re-run the trusted review protocol checks, including after ZIP extraction."""
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import DIR, HERE, load, regenerate


class Replay(unittest.TestCase):
    def test_tables(self):
        for name, text in regenerate(*load()).items():
            self.assertEqual((DIR / name).read_text(), text)

    def test_reject_corrupt_evidence(self):
        for token in ["review stale 1", "review error wrong review id", "review loaded applied",
                      "review loaded original", "replay_mode serial release", "draw_stage fourth",
                      "predicate_stage ", "maximum resident set size", "complete_ns=", "1 passed"]:
            with self.subTest(token=token):
                header, events, inputs = load()
                self.assertIn(token, events[0]["output"])
                events[0]["output"] = events[0]["output"].replace(token, "missing", 1)
                with self.assertRaises((AssertionError, ValueError)):
                    regenerate(header, events, inputs)

    def test_reject_order_thread_or_source_drift(self):
        for case in ["order", "thread", "patch", "original"]:
            with self.subTest(case=case):
                header, events, inputs = load()
                if case == "order":
                    events.reverse()
                elif case == "thread":
                    events[1]["output"] = events[1]["output"].replace("ThreadId(", "ThreadId(9", 1)
                elif case == "patch":
                    inputs["candidate.patch"] += "x"
                else:
                    inputs["app/components/avatar.luau"] += "x"
                with self.assertRaises(AssertionError):
                    regenerate(header, events, inputs)

    def test_extracted(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root / "study.zip", "w") as z:
                for directory in (HERE, DIR, HERE.parent / "review-scale"):
                    for path in directory.iterdir():
                        if path.is_file() and (directory != HERE.parent / "review-scale"
                                               or path.name in ("record.py", "verify.py")):
                            z.write(path, path.relative_to(HERE.parent))
            with ZipFile(root / "study.zip") as z:
                z.extractall(root)
            subprocess.run([sys.executable, "-IB", "replay-stages/report.py"], cwd=root,
                           check=True, timeout=20)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
