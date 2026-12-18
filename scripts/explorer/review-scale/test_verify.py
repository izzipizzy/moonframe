"""Exercise the offline checker with in-memory changes to real recordings."""
import json
import unittest

from verify import DIR, parse, reports, runs


class ReviewScale(unittest.TestCase):
    def test_rebuild(self):
        samples = [s for arm in ("baseline", "optimized") for host in ("gpui", "rune")
                   for s in runs(DIR, arm, host)]
        for name, result in reports(samples).items():
            self.assertEqual(result, (DIR / name).read_text())

    def test_reject_corruption(self):
        for arm in ("baseline", "optimized"):
            for host in ("gpui", "rune"):
                original = json.loads((DIR / f"{arm}-{host}.jsonl").read_text().splitlines()[1])
                for first, replacement in [
                    ("review stale 1", "review written 1"),
                    ("review loaded applied", "review reload unverified"),
                    ("review loaded original", "review loaded applied"),
                    ("complete_ns=", "unknown_ns="),
                    ("review_timing id=3", "review_timing id=1"),
                    ("review ready 3 undo", "review ready 2 undo"),
                    ('"selected":["1","3"', '"selected":["1","1"'),
                ]:
                    with self.subTest(host=host, arm=arm, field=first):
                        self.assertIn(first, original["output"])
                        bad = dict(original, output=original["output"].replace(first, replacement))
                        with self.assertRaises((AssertionError, ValueError)):
                            parse(bad, host, arm)


if __name__ == "__main__":
    unittest.main()
