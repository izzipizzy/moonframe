import tempfile
import unittest
from pathlib import Path

from corpus import fingerprint


class CorpusTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.a = self.root / "private-a.jpg"
        self.b = self.root / "private-b.jpeg"
        self.a.write_bytes(b"\xff\xd8\xffa")
        self.b.write_bytes(b"\xff\xd8\xffb")

    def test_digest_follows_sequence_without_paths(self):
        result = fingerprint(self.root, 2)
        self.assertNotIn("private", str(result))
        self.assertEqual(result["distinct_bytes"], 8)
        self.assertEqual(result, fingerprint(self.root, 2))
        self.a.rename(self.root / "private-c.jpg")
        self.assertNotEqual(result, fingerprint(self.root, 2))

    def test_reject_duplicate_and_short_inputs(self):
        with self.assertRaisesRegex(ValueError, "expected 20000"):
            fingerprint(self.root, 20000)
        self.b.write_bytes(self.a.read_bytes())
        with self.assertRaisesRegex(ValueError, "duplicate"):
            fingerprint(self.root, 2)
        self.b.write_bytes(b"not an image")
        with self.assertRaisesRegex(ValueError, "header"):
            fingerprint(self.root, 2)

    def test_reject_symlinks(self):
        self.b.unlink()
        try:
            self.b.symlink_to(self.a)
        except OSError:
            self.skipTest("cannot create symlinks on this host")
        with self.assertRaisesRegex(ValueError, "regular file"):
            fingerprint(self.root, 2)
