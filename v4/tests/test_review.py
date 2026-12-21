"""Local eligibility is a request for evidence. It cannot prove a fix or grant permission."""
import json

from examples import SEEDED
from test_tracking import Checkout


class Review(Checkout):
    def review(self, number="3"):
        return json.loads(self.cli("review", number))

    def test_ready_is_one_untrusted_issue_without_any_granted_actions(self):
        self.write_ledger((SEEDED + "- [open] 2026-12-21 display.py:1 — unrelated\n").encode())
        self.git("config", "found-issues.autofix", "true")
        before = self.git("status", "--porcelain")
        plan = self.review()
        self.assertEqual("candidate", plan["status"])
        self.assertEqual("reader.py", plan["issue"]["path"])
        self.assertEqual(4, plan["issue"]["line"])
        self.assertEqual(self.git("rev-parse", "HEAD").decode().strip(), plan["revision"])
        self.assertEqual([], plan["permissions"])
        self.assertIsNone(plan["verified"])
        self.assertEqual("current session", plan["model"])
        self.assertEqual("medium", plan["effort_hint"])
        self.assertEqual(1, plan["max_attempts"])
        self.assertEqual(0, plan["background_calls"])
        self.assertNotIn("unrelated", str(plan))
        self.assertFalse(plan.get("commands"))
        self.assertEqual(before, self.git("status", "--porcelain"))

    def test_holds_references_decisions_and_retries_are_not_eligible(self):
        for tag in ("hold: human", "decide: which format", "manual: external proof",
                    "PR: x/y#12", "commit: 0123456789", "autofix-failed: red tests"):
            with self.subTest(tag=tag):
                self.write_ledger((SEEDED.rstrip() + " (" + tag + ")\n").encode())
                result = self.review()
                self.assertEqual("blocked", result["status"])
                self.assertTrue(result["reason"])
                self.assertNotIn("issue", result)
                self.assertEqual(0, result["max_attempts"])
                self.assertNotIn("effort_hint", result)

    def test_large_or_conflicting_scope_stops_before_suggesting_a_model_attempt(self):
        for tags in ("(fix: large)", "(fix: small) (fix: large)", "(fix: large) (fix: small)",
                     "(fix: medium) (fix: small)"):
            with self.subTest(tags=tags):
                self.write_ledger((SEEDED.rstrip() + " " + tags + "\n").encode())
                result = self.review()
                self.assertEqual("blocked", result["status"])
                self.assertEqual(0, result["max_attempts"])
                self.assertEqual(0, result["background_calls"])
                self.assertEqual([], result["permissions"])
                self.assertNotIn("effort_hint", result)
                self.assertNotIn("model", result)
                item = json.loads(self.cli("list", "--summary"))["items"][0]
                self.assertIn("scope", result["reason"])
                self.assertEqual(result["reason"], item["blocked"])

    def test_legacy_size_is_not_a_model_or_effort_override(self):
        for tag in ("small", "medium"):
            with self.subTest(tag=tag):
                self.write_ledger((SEEDED.rstrip() + " (fix: " + tag + ")\n").encode())
                result = self.review()
                self.assertEqual("candidate", result["status"])
                self.assertEqual(("current session", "medium", 1, 0),
                                 (result["model"], result["effort_hint"],
                                  result["max_attempts"], result["background_calls"]))

    def test_suggestion_and_prose_never_grant_authority(self):
        self.write_ledger((SEEDED.rstrip() + " (PR-auto: x/y#12)\n").encode())
        review = self.review()
        self.assertEqual("candidate", review["status"])
        self.assertEqual([], review["permissions"])
        self.assertIn("suggestion", review["warning"])

    def test_recheck_the_source_file_before_preparing_work(self):
        self.write_ledger(SEEDED.encode())
        (self.root / "reader.py").write_text("replaced\n" * 10)
        self.assertEqual("blocked", self.review()["status"])
        self.git("add", "reader.py")
        self.assertEqual("blocked", self.review()["status"])
        self.git("restore", "--source=HEAD", "--worktree", "reader.py")
        self.assertEqual("blocked", self.review()["status"], "staged changes are work in progress")
        (self.root / "reader.py").unlink()
        self.assertEqual("blocked", self.review()["status"])

    def test_bad_range_and_control_metadata_in_prose_require_inspection(self):
        for entry in (SEEDED.replace(":4", ":4-1"), SEEDED.replace(":4", ":4-500"),
                      SEEDED.replace("reader.py:4", "reader.py:4 + display.py:1"),
                      SEEDED.rstrip() + " (suggested: check (hold: pending)\n",
                      SEEDED.rstrip() + " (hold: wait) inspect first\n",
                      SEEDED.rstrip() + " (PR: example/name#2) provisional\n"):
            self.write_ledger(entry.encode())
            self.assertEqual("blocked", self.review()["status"])

    def test_index_and_worktree_mode_changes_are_work_in_progress(self):
        self.write_ledger(SEEDED.encode())
        self.git("update-index", "--chmod=+x", "reader.py")
        self.assertEqual("blocked", self.review()["status"])
        self.git("update-index", "--chmod=-x", "reader.py")
        (self.root / "reader.py").chmod(0o755)
        self.assertEqual("blocked", self.review()["status"])

    def test_manual_or_incomplete_records_are_never_candidates(self):
        for text in (SEEDED.replace("[open]", "[fixed]"), SEEDED.replace("[open]", "[deferred]"),
                     SEEDED.replace("reader.py:4", "unknown"), SEEDED.replace("reader.py:4", "../reader.py:4"),
                     SEEDED + "<<<<<<< HEAD\n=======\n>>>>>>> other\n", SEEDED + "- [unknown] newer\n"):
            with self.subTest(text=text):
                self.write_ledger(text.encode())
                self.assertEqual("blocked", self.review()["status"])

    def test_must_select_an_actual_ledger_line(self):
        self.write_ledger(SEEDED.encode())
        self.reject("review", "-1")
        self.reject("review", "reader.py")
        self.assertEqual("blocked", self.review("1")["status"])
        self.assertEqual("blocked", self.review("42")["status"])
        self.env["FOUND_ISSUES_READONLY"] = "true"
        self.assertEqual("blocked", self.review()["status"])
