import tempfile
from pathlib import Path
import unittest

import examples
from holdout import expected, verify


class Cases(unittest.TestCase):
    def test_reproduction_fails_before_fix_and_holdout_catches_partial_fixes(self):
        local = {}
        exec(examples.SOURCE, local)
        with self.assertRaises(AssertionError):
            verify(local["rows"])
        with self.assertRaises(AssertionError):
            verify(lambda s: s.splitlines())
        with self.assertRaises(AssertionError):
            verify(lambda s: [v for v in s.split("\n") if v])
        self.assertEqual(["", "a\r", "é"], expected("\na\r\né"))
        self.assertEqual(21845, verify(lambda s: s.split("\n")[:-1] if not s or s.endswith("\n")
                                       else s.split("\n")))

    def test_checkouts_are_new_and_holdout_is_private(self):
        with tempfile.TemporaryDirectory() as directory:
            for task in examples.PROMPTS:
                root = Path(directory) / task
                examples.seed(root, task)
                self.assertFalse((root / "holdout.py").exists())
                with self.assertRaises(FileExistsError):
                    examples.seed(root, task)
                self.assertEqual(task != "capture", (root / "docs/found-issues.md").exists())
