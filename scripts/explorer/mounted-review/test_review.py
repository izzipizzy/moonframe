"""Synthetic decision files live only in these unit tests' private directories."""
import shutil
import tempfile
import unittest
from pathlib import Path

import review


class Gate(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.gate = Path(scratch.name)
        self.root = self.gate / "project"
        for path in review.INPUTS:
            local = self.root / path.removeprefix("app/").removeprefix("examples/cairn/")
            local.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(review.ROOT / path, local)
        self.target = self.root / review.TARGET.removeprefix("app/")
        self.reply = self.gate / "live-decision.json"
        review.save(self.gate / "live-request.json", review.request())

    def act(self, phase="apply", revision="first"):
        return review.decide(self.gate, self.root, "rune", phase, revision)

    def test_missing_foreign_extra_duplicate(self):
        with self.assertRaises(ValueError):
            self.act()
        for invalid in [
            '{"proposal":"other","decision":"approve"}',
            '{"proposal":"cairn-empty-1","decision":"approve","text":"other"}',
            '{"proposal":"cairn-empty-1","decision":"refuse","decision":"approve"}',
        ]:
            self.reply.write_text(invalid)
            with self.assertRaises(ValueError):
                self.act()

    def test_refuse_once(self):
        review.save(self.reply, {"proposal": review.PROPOSAL, "decision": "refuse"})
        self.assertEqual(self.act(), "refuse")
        with self.assertRaises(FileExistsError):
            self.act()

    def test_only_exact_bytes_and_fresh_restore(self):
        review.save(self.reply, {"proposal": review.PROPOSAL, "decision": "approve"})
        source = self.target.read_text()
        self.target.write_text(source + "\n")
        with self.assertRaises(ValueError):
            self.act()
        self.target.write_text(source)
        self.assertEqual(self.act(), "approve")
        with self.assertRaises(ValueError):
            self.act("restore", "new")
        self.target.write_text(source.replace('"No matching commands"', '"No commands found"'))
        with self.assertRaises(ValueError):
            self.act("restore")
        self.assertEqual(self.act("restore", "new"), "approve")


if __name__ == "__main__":
    unittest.main()
