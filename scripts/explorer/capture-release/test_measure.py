"""Exercise replay against the sealed payload and independent in-memory corruptions."""
from copy import deepcopy
import unittest

from measure import DIR, read, regenerate


class Release(unittest.TestCase):
    def test_rebuild(self):
        for name, contents in regenerate(*read(DIR)).items():
            self.assertEqual(contents, (DIR / name).read_text())

    def test_reject(self):
        header, original, inputs = read(DIR)
        for i, field, old, new in [
            (0, "output", "budget_split", "omitted"),
            (1, "output", "debug_assertions=false", "debug_assertions=true"),
            (1, "output", "guard=baseline", "guard=optimized"),
            (2, "output", "review stale 1", "review written 1"),
            (4, "output", "review loaded applied", "review loaded original"),
            (5, "output", "review loaded original", "review loaded applied"),
            (7, "output", "complete_ns=", "missing_ns="),
            (8, "output", '"selected":["1","3"', '"selected":["1","1"'),
        ]:
            with self.subTest(index=i, field=old):
                changed = deepcopy(original)
                self.assertIn(old, changed[i][field])
                changed[i][field] = changed[i][field].replace(old, new, 1)
                with self.assertRaises((AssertionError, ValueError)):
                    regenerate(header, changed, inputs)
        for field, value in [("binary", "0" * 64), ("start_load", []), ("code", 124)]:
            with self.subTest(field=field):
                changed = deepcopy(original)
                changed[1][field] = value
                with self.assertRaises(AssertionError):
                    regenerate(header, changed, inputs)
        with self.assertRaises(AssertionError):
            regenerate(header, original, dict(inputs, **{"selector.rs": "changed"}))


if __name__ == "__main__":
    unittest.main()
