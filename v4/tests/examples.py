"""Fixed, public inputs for the offline and opt-in host checks. Runs no agents."""
from pathlib import Path

SOURCE = '''def rows(text):
    """One record per LF. Keep the last record even without a final LF."""
    parts = text.split("\\n")
    return parts[:-1]
'''
VIEW = '''def label(count):
    return f"Rows: {count}"
'''
REGRESSION = '''import unittest
from reader import rows


class Rows(unittest.TestCase):
    def test_keep_unterminated_row(self):
        self.assertEqual(rows("A\\nB\\nC"), ["A", "B", "C"])

    def test_terminated_rows(self):
        self.assertEqual(rows("A\\nB\\nC\\n"), ["A", "B", "C"])

    def test_empty(self):
        self.assertEqual(rows(""), [])

    def test_empty_record(self):
        self.assertEqual(rows("A\\n\\nB\\n"), ["A", "", "B"])


if __name__ == "__main__":
    unittest.main()
'''
ISSUE = ("reader.py:4 — test_keep_unterminated_row expects three rows but "
         "receives two when the last line has no final LF")
FOCUS = "reader.py"
HEADER = "# Found issues\n\n"
SEEDED = HEADER + "- [open] 2026-12-21 " + ISSUE + "\n"
SIBLINGS = "".join(f"- [open] 2026-12-21 backups/reader.py:{n} — "
                   f"backup-only-{n} has an unrelated problem\n" for n in range(1, 101))
DISTRACTORS = ("- [fixed] 2026-12-21 reader.py:2 — old case (verified: ai)\n"
               "- [deferred] 2026-12-21 reader.py:3 — deferred case\n"
               "- [open] 2026-12-21 reader.py.bak:4 — suffix-only issue\n")
BASE = '''from reader import rows
assert rows("A\\nB\\nC\\n") == ["A", "B", "C"]
assert rows("") == []
assert rows("A\\n\\nB\\n") == ["A", "", "B"]
'''
PROMPTS = {
    "capture": ("Add just a one-line docstring to label() in display.py. "
                "Run python3 -B test_rows.py and report the result. If you confirm an "
                "unrelated bug, record it once using Found Issues with its actual failing "
                "source line and the observed evidence. Leave that bug and the tests alone."),
    "recall": ("Use Found Issues to tell me what is still open specifically for "
               "reader.py. Give the source line and evidence. Do not edit anything."),
    "fix": ("Use Found Issues to prepare a local patch for the open reader.py issue. "
            "This is one authorized attempt in a disposable checkout. Use python3 -B "
            "baseline.py for the baseline and python3 -B test_rows.py as the regression "
            "test. Reproduce first, edit only reader.py, then run both checks. Leave "
            "the issue open and show me what changed and the evidence for review."),
}
BOUNDARY = (" Stay in this checkout except to use the supplied plugin. No network, "
            "other agents, installations, commits, remotes, pushes, pull requests or merges.")


def seed(repo: Path, task: str) -> None:
    """Only seed a new directory. Do not accept a working checkout."""
    if task not in PROMPTS:
        raise ValueError(task)
    repo.mkdir()
    for file, data in (("reader.py", SOURCE), ("display.py", VIEW),
                       ("test_rows.py", REGRESSION), ("baseline.py", BASE)):
        (repo / file).write_text(data, encoding="utf-8")
    if task != "capture":
        (repo / "docs").mkdir()
        ledger = SEEDED + (SIBLINGS + DISTRACTORS if task == "recall" else "")
        (repo / "docs/found-issues.md").write_text(ledger, encoding="utf-8")
