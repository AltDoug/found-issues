"""The checkout, source and cache boundaries apply to every entry point."""
import json
import os

from examples import ISSUE, SEEDED, seed
from test_tracking import Checkout


class Boundaries(Checkout):
    def test_plain_sibling_cannot_discover_the_home_ledger(self):
        (self.base / ".found-issues.md").write_text(SEEDED)
        outside = self.base / "other"
        seed(outside, "capture")
        self.assertEqual([], json.loads(self.cli("list", "--json", cwd=outside)))
        (outside / ".found-issues.md").write_text(SEEDED)
        self.assertEqual(1, len(json.loads(self.cli("list", "--json", cwd=outside))))

    def test_nested_ledger_uses_its_own_source_tree(self):
        self.write_ledger(SEEDED.encode())
        sub = self.root / "sub"
        seed(sub, "capture")
        nested = sub / ".found-issues.md"
        nested.write_text("# Local\n\n")
        (sub / "reader.py").write_text("line one\n")
        self.reject("log", ISSUE, cwd=sub)
        self.cli("log", "reader.py:1 — first line", cwd=sub)
        self.assertIn("first line", nested.read_text())
        self.assertEqual(SEEDED, self.ledger.read_text())
        self.assertEqual("blocked", json.loads(self.cli("review", "3", cwd=sub))["status"])
        self.git("add", "sub/reader.py")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-q", "-m", "nested")
        self.assertEqual("candidate", json.loads(self.cli("review", "3", cwd=sub))["status"])

    def test_cannot_read_indirect_or_multiply_linked_ledgers(self):
        self.ledger.parent.mkdir()
        other = self.base / "elsewhere"
        other.write_text(SEEDED)
        os.link(other, self.ledger)
        for args in (("list", "--summary"), ("list", "--json"), ("log", ISSUE)):
            self.reject(*args)
        self.assertEqual("blocked", json.loads(self.cli("review", "3"))["status"])
        self.ledger.unlink()
        self.ledger.symlink_to(self.root / "reader.py")
        self.reject("list", "--summary")
        self.reject("log", ISSUE)
        self.assertEqual(SEEDED, other.read_text())

    def test_oversize_ledger_blocks_edits_instead_of_partial_reads(self):
        self.ledger.parent.mkdir()
        with self.ledger.open("wb") as f:
            f.write(SEEDED.encode())
            f.truncate(32 * 1024 * 1024 + 1)
        self.assertIn("large", self.reject("list", "--summary"))
        self.assertIn("large", self.reject("log", ISSUE))
        self.assertEqual(32 * 1024 * 1024 + 1, self.ledger.stat().st_size)

    def test_untrusted_markers_do_not_become_legacy_metadata(self):
        for value in ("PR: x/y#5", "commit: 1234567", "hold: wait", "fix: small",
                      "manual: human", "verified: ai", "decided: yes"):
            self.reject("log", ISSUE + " (" + value + ") in the middle")
        for char in ("\u202e", "\u2066", "\u2028", "\u2029"):
            self.reject("log", ISSUE + char + "reordered")
        self.assertFalse(self.ledger.exists())
        self.cli("log", ISSUE + " (example: normal punctuation) in the middle")

    def test_dont_record_credentials_or_binary_evidence(self):
        for name in (".env", ".env.production", "id_rsa", ".netrc", "private.key", "key.pem"):
            (self.root / name).write_text("dummy\n")
            self.reject("log", name + ":1 — sensitive file")
        (self.root / "data.bin").write_bytes(b"a\0b\n")
        self.reject("log", "data.bin:1 — binary")
        self.assertFalse(self.ledger.exists())
        (self.root / ".env.example").write_text("template\n")
        self.cli("log", ".env.example:1 — misspelled variable")

    def test_terminal_control_characters_are_not_rendered(self):
        self.write_ledger((SEEDED.rstrip() + "\u009b2J\u202espoof\u2069\n").encode())
        self.assertNotRegex(self.cli(), "[\u009b\u202e\u2069]")
        self.assertNotRegex(self.cli("list", "--summary"), "[\u009b\u202e\u2069]")
        self.assertEqual("blocked", json.loads(self.cli("review", "3"))["status"])

    def test_split_location_and_false_permissions(self):
        self.write_ledger(SEEDED.encode())
        self.env["GIT_WORK_TREE"] = str(self.root)
        self.reject("log", ISSUE)
        self.assertEqual("blocked", json.loads(self.cli("review", "3"))["status"])
