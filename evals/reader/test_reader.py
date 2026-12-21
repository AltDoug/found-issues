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

    def test_literal_open_parenthesis_in_a_suggestion(self):
        raw = "- [open] 2026-12-21 src/x:1 — fails (suggested: allow ( in text) (fix: small)"
        self.seed(raw.encode())
        validate(self.invoke(), [expected(1, raw, "src/x", "fails", line=1,
                                          suggested="allow ( in text", fix_tag="small")])

    def test_two_numbered_locations_keep_the_first_without_joining_filenames(self):
        raw = "- [open] 2026-12-21 src/a:37 + src/b:134 — compare both"
        self.seed(raw.encode())
        validate(self.invoke(), [expected(1, raw, "src/a", "compare both", line=37)])

    def test_control_bytes_crlf_and_quotes(self):
        raw = '- [open] 2026-12-21 src/x — héllo "x"\\\t=β'
        self.seed((raw.replace('héllo', 'hé\x1bllo') + '\r\n').encode())
        if os.environ.get("FI_CHECK_V4"):
            raw = raw.replace("héllo", "hé�llo")
        validate(self.invoke(), [expected(1, raw, "src/x", raw.split(" — ")[1])])

    def test_last_crlf_missing_only_the_final_lf(self):
        raw = "- [open] 2026-12-21 a:1 — retry (hold: human)"
        self.seed(("# notes\r\n" + raw + "\r").encode())
        validate(self.invoke(), [expected(2, raw, "a", "retry", line=1, hold="human")])

    @unittest.skipUnless(os.environ.get("FI_CHECK_V4"), "3.16.1 walks logical parents")
    def test_symlink_into_another_checkout_does_not_inherit_a_parent(self):
        self.seed(simple(1)[0])
        inner = self.repo / "nested"
        (inner / "child").mkdir(parents=True)
        (inner / ".git").write_text("gitdir: ../elsewhere\n")
        alias = self.repo / "shortcut"
        alias.symlink_to("nested/child", target_is_directory=True)
        validate(self.invoke("--cwd", alias), [])
        data, rows = simple(2)
        self.seed(data, inner / ".found-issues.md")
        validate(self.invoke(f"--cwd={alias}"), rows)

    @unittest.skipUnless(os.environ.get("FI_CHECK_V4"), "3.16.1 treats the separator as a path")
    def test_omitted_location_keeps_the_symptom_and_annotations(self):
        raw = "- [open] [!] 2026-12-21 — no location (PR: a/b#3) (hold: pending)"
        later = "- [open] 2026-12-21 — other — details (decide: proceed?)"
        self.seed((raw + "\n" + later).encode())
        validate(self.invoke(), [expected(1, raw, None, "no location", critical=True,
                                          prs="a/b#3", hold="pending"),
                                 expected(2, later, None, "other — details", decide="proceed?")])

    @unittest.skipUnless(os.environ.get("FI_CHECK_V4"), "3.16.1 drops embedded controls")
    def test_corruption_cannot_end_prose_or_join_reference_tokens(self):
        cases = [
            ("before", {}),
            ("example (PR: ab/c#4)\x00 in prose", {}),
            ("demo (P\x1bR: ab/c#4)", {}),
            ("demo (verified: a\ri)", {}),
            ("x\x00y (hold: pending)", {"hold": "pending"}),
            ("after (PR-auto: a/b#1)", {"prs_auto": "a/b#1"}),
        ]
        lines = [f"- [open] 2026-12-21 c — {text}" for text, _ in cases]
        self.seed("\r\n".join(lines).encode())
        def visible(s):
            return s.translate({0: "�", 27: "�", 13: "�"})
        symptoms = [visible(x[0]) for x in cases[:3]] + ["demo", "x�y", "after"]
        rows = [expected(i, visible(raw), "c", symptom, **tags)
                for i, (raw, symptom, (_, tags)) in enumerate(zip(lines, symptoms, cases), 1)]
        validate(self.invoke(), rows)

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

    def test_alternating_plain_and_tagged_records(self):
        lines = [
            "- [open] 2026-12-21 file.txt:1 — wait (hold: check)",
            '- [fixed] [!] 2026-12-21 src/f.py:00-08 — "quoted" — after 2027-01-01  ',
            "- [deferred] 2026-12-21 topic — later",
            "- [open] 2026-12-21 a.sh:012 func ~20 — parse() returns",
            "- [open] 2026-12-21 b.sh fn ~305 — other (fix: intention)",
            "- [open] 2026-12-21 file.txt:2 — 0",
        ]
        self.seed("\n".join(lines).encode())
        validate(self.invoke("--status=all"), [
            expected(1, lines[0], "file.txt", "wait", line=1, hold="check"),
            expected(2, lines[1], "src/f.py", '"quoted" — after 2027-01-01',
                     critical=True, line=0, line_end=8, status="fixed"),
            expected(3, lines[2], "topic", "later", status="deferred"),
            expected(4, lines[3], "a.sh", "parse() returns", line=12),
            expected(5, lines[4], "b.sh", "other (fix: intention)"),
            expected(6, lines[5], "file.txt", "0", line=2),
        ])

    @unittest.skipUnless(os.environ.get("FI_CHECK_V4"), "3.16.1 truncates locations at spaces")
    def test_path_with_spaces_and_numeric_suffix(self):
        raw = "- [open] 2026-12-21 src/my file.py:004-008 — keep the full path"
        plus = "- [open] 2026-12-21 src/a + b.ts:9 — a single file"
        self.seed((raw + "\n" + plus).encode())
        validate(self.invoke(), [expected(1, raw, "src/my file.py", "keep the full path",
                                         line=4, line_end=8),
                                 expected(2, plus, "src/a + b.ts", "a single file", line=9)])

    @unittest.skipUnless(os.environ.get("FI_CHECK_V4"), "3.16.1 promotes prose to metadata")
    def test_prose_is_not_verification_or_a_hold(self):
        text = ("Examples (verified: ai) (fixed: 2027-01-01) (hold: stop) "
                "(mute-until: 2027-01-01) in a guide")
        raw = f"- [open] 2026-12-21 src/f:1 — {text}"
        note = "old entry (verified: ai) (fixed: 2026-12-21 — see retry() note)"
        archived = f"- [fixed] 2026-12-21 src/f:1 — {note}"
        self.seed((raw + "\n" + archived).encode())
        validate(self.invoke("--status=all"), [expected(1, raw, "src/f", text, line=1),
                                               expected(2, archived, "src/f", note, line=1, status="fixed")])

    def test_an_abstract_topic_and_an_invalid_date_are_not_spaced_paths(self):
        raw = "- [open] 2026-12-21 dead code: lib/file.sh:34 — unused"
        invalid = "- [open] unknown src/file.sh:1 — no date"
        self.seed((raw + "\n" + invalid).encode())
        validate(self.invoke(), [expected(1, raw, "dead", "unused"),
                                 expected(2, invalid, "-", "no date", date=None)])

    def test_cleaning_control_bytes_never_promotes_a_status(self):
        raw = "- [open] 2026-12-21 a — a"
        self.seed(("- [op\x1ben] 2026-12-21 skip — bad\n" + raw).encode())
        validate(self.invoke(), [expected(2, raw, "a", "a")])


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
