"""Black-box checks. FI_READER selects exactly one executable, never a fallback."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from fixtures import mixed, simple, expected, environment, validate


ROOT = Path(__file__).resolve().parents[2]
READER = Path(os.environ.get("FI_READER", ROOT / "bin/found-issues")).resolve(strict=True)


class Reader(unittest.TestCase):
    def setUp(self):
        sandbox = tempfile.TemporaryDirectory(prefix="reader checks ")
        self.addCleanup(sandbox.cleanup)
        self.root = Path(sandbox.name)
        self.repo = self.root / "checkout with space"
        self.repo.mkdir()
        (self.repo / ".git").mkdir()
        self.env = environment(self.root)
        self.ledger = self.repo / "docs" / "found-issues.md"

    def seed(self, data, path=None):
        path = path or self.ledger
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def invoke(self, *args, cwd=None, error=None):
        def snapshot():
            return {p: p.read_bytes() if p.is_file() else None for p in self.root.rglob("*")}

        before = snapshot()
        result = subprocess.run([READER, "list", "--json", *args],
                                env=self.env, cwd=cwd or self.repo, timeout=20,
                                capture_output=True)
        self.assertEqual(snapshot(), before, "read-only listing modified the fixture")
        self.assertEqual(result.returncode, 2 if error else 0, result.stderr)
        if error:
            self.assertEqual(result.stdout, b"")
            self.assertEqual(result.stderr.decode(), f"found-issues list: {error}\n")
        else:
            self.assertEqual(result.stderr, b"")
            return result.stdout

    def test_missing_empty_and_parent_boundary(self):
        self.seed(simple(1)[0], self.root / ".found-issues.md")
        validate(self.invoke(), [])
        self.seed(b"")
        validate(self.invoke(), [])

    def test_case_precedence_and_linked_worktree(self):
        data, rows = simple(2)
        self.seed(data, self.repo / "Docs" / "Found-Issues.md")
        self.seed(simple(3)[0], self.repo / ".found-issues.md")
        child = self.repo / "sub" / "dir"
        child.mkdir(parents=True)
        validate(self.invoke(cwd=child), rows)
        self.seed(simple(1)[0])
        validate(self.invoke(cwd=child), simple(1)[1])
        (child / ".git").write_text("gitdir: ../unavailable\n")
        validate(self.invoke(cwd=child), [])
        self.env["CLAUDE_PROJECT_DIR"] = str(self.repo)
        validate(self.invoke(cwd=self.root), simple(1)[1])
        validate(self.invoke("--cwd", child), [])
        validate(self.invoke(f"--cwd={self.root}"), [])

    def test_dotfile_and_ignored_json_path_filter(self):
        data, rows = simple(2)
        self.seed(data, self.repo / ".found-issues.md")
        validate(self.invoke("--path", "src/p1.py"), rows)
        validate(self.invoke("--path=src/p1.py"), rows)

    def test_statuses_conflicts_and_unterminated_last_record(self):
        data, rows = mixed()
        self.seed(data)
        self.assertEqual([r["line_no"] for r in rows[:3]], [3, 5, 11])
        self.assertFalse(data.endswith(b"\n"))
        validate(self.invoke("--status=all"), rows)
        for status in ("open", "deferred", "fixed"):
            filtered = [r for r in rows if r["status"] == status]
            validate(self.invoke("--status", status), filtered)
            if status == "open":
                validate(self.invoke(), filtered)

    def test_annotations_in_prose_are_not_authority(self):
        symptom = 'Use (PR: a/b#99) as an example (fix: typo) in foo()'
        raw = f"- [open] 2026-12-21 src/x:1 — {symptom}"
        self.seed((raw + "\n").encode())
        validate(self.invoke(), [expected(1, raw, "src/x", symptom, line=1)])

    def test_control_bytes_crlf_and_quotes(self):
        raw = '- [open] 2026-12-21 src/x — héllo "x"\\\t=β'
        self.seed((raw.replace('héllo', 'hé\x1bllo') + '\r\n').encode())
        validate(self.invoke(), [expected(1, raw, "src/x", 'héllo "x"\\\t=β')])

    def test_missing_values_and_unknown_arguments(self):
        for arg, message in [
            ("--cwd", "--cwd requires a path"),
            ("--path", "--path requires a path"),
            ("--status", "--status requires a value (open|deferred|fixed|all)"),
            ("--status=s", "invalid --status: s (use open|deferred|fixed|all)"),
            ("--unsupported", "unknown option: --unsupported"),
        ]:
            with self.subTest(arg=arg):
                self.invoke(arg, error=message)

    def test_first_number_and_multiple_annotations(self):
        raw = ("- [open] 2026-12-21 a/b:src/f.rs:001,9-10 — retry on = "
               "(PR: a/b#6) (PR: a/b#7) (commit: 123abcd) (commit: a000000)")
        self.seed(raw.encode())
        validate(self.invoke(), [expected(1, raw, "a/b:src/f.rs", "retry on =",
                 line=1, prs="a/b#6,a/b#7", commits="123abcd,a000000")])

    def test_same_line_distinct_symptoms(self):
        entries = [(f"- [open] 2026-12-21 a:3 — {s}", s) for s in ("a()", "b()")]
        self.seed("\n".join(line for line, _ in entries).encode())
        validate(self.invoke(), [expected(i, raw, "a", s, line=3)
                                for i, (raw, s) in enumerate(entries, 1)])


class Oracle(unittest.TestCase):
    def test_rejects_truncation_missing_fields_types_and_order(self):
        _, rows = simple(2)
        self.assertEqual(len(rows[0]), 27)
        for wrong in ([], rows[:1], rows[::-1], [{}, rows[1]],
                      [dict(rows[0], critical=0), rows[1]],
                      [dict(rows[0], line=1.0), rows[1]]):
            with self.assertRaises(ValueError):
                validate(json.dumps(wrong).encode(), rows)
        with self.assertRaises(ValueError):
            validate(b"", rows)
