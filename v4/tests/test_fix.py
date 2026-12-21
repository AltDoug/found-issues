"""Exercise the same local fix contract from each host, without a model or a remote."""
import fcntl
import json
import os
import shutil
import sys
import unittest

from examples import SEEDED, SOURCE
from test_tracking import Checkout

CASE = "test_rows.Rows.test_keep_unterminated_row"
CHECK = ["python3", "-B", "-m", "unittest", "-v", "test_rows"]
EXPECT = "Lists differ"
CORRECT = SOURCE.replace("return parts[:-1]", 'return parts[:-1] if parts[-1] == "" else parts')


class Selection(Checkout):
    def test_multi_location_or_policy_work_requires_manual_review(self):
        self.write_ledger(SEEDED.replace("reader.py:4", "reader.py:2,4").encode())
        self.assertEqual("blocked", json.loads(self.cli("review", "3"))["status"])
        for path in ("AGENTS.md", "conftest.py", "build.rs"):
            (self.root / path).write_text(SOURCE)
        self.git("add", "AGENTS.md", "conftest.py", "build.rs")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "project policy")
        for path in ("AGENTS.md", "conftest.py", "build.rs"):
            self.write_ledger(SEEDED.replace("reader.py", path).encode())
            self.assertEqual("blocked", json.loads(self.cli("review", "next"))["status"])

    def test_ticket_distinguishes_detached_head_from_branch_with_an_ambiguous_tag(self):
        self.write_ledger(SEEDED.encode())
        sha = self.git("rev-parse", "HEAD").decode().strip()
        self.git("update-ref", "refs/tags/HEAD", sha)
        attached = json.loads(self.cli("review", "3"))["ticket"]
        self.git("checkout", "--detach", "-q", sha)
        detached = json.loads(self.cli("review", "3"))["ticket"]
        self.assertNotEqual(attached, detached)

    def test_duplicate_evidence_cannot_bypass_active_work_or_a_hold(self):
        linked = SEEDED.splitlines()[-1] + " (PR: org/project#5)\n"
        another = "- [open] 2026-12-21 reader.py:4 — a different bug\n"
        for suffix in (linked, linked.replace("[open]", "[deferred]"),
                       linked.replace("PR: org/project#5", "hold: wait"),
                       linked.replace("reader.py:4", "reader.py:4-4")):
            self.write_ledger((SEEDED + another + suffix).encode())
            self.assertEqual("blocked", json.loads(self.cli("review", "3"))["status"])
            self.assertEqual(4, json.loads(self.cli("review", "next"))["issue"]["line_no"])
        self.write_ledger((SEEDED + linked.replace("[open]", "[fixed]")).encode())
        self.assertEqual(3, json.loads(self.cli("review", "next"))["issue"]["line_no"])

    def test_next_skips_unready_rows_and_prioritizes_critical_issues(self):
        ignored = "".join(SEEDED.splitlines()[-1] + f" case {i} (hold: wait)\n" for i in range(250))
        rows = ignored + SEEDED.splitlines()[-1] + "\n"
        rows += "- [open] [!] 2026-12-21 gone.py:8 — stale\n"
        rows += "- [open] [!] 2026-12-21 reader.py:2 — linked (PR-auto: x/y#2)\n"
        rows += "- [open] [!] 2026-12-21 display.py:1 — wrong label (fix: small)\n"
        self.write_ledger(rows.encode())
        selected = json.loads(self.cli("review", "next"))
        self.assertEqual(254, selected["issue"]["line_no"])
        self.assertEqual(json.loads(self.cli("review", "254"))["ticket"], selected["ticket"])
        self.assertLess(len(json.dumps(selected)), 1024)
        self.assertNotIn("wrong label", self.cli("review", "253"))
        self.assertIsNone(json.loads(self.cli("review", "253")).get("ticket"))
        self.assertEqual([], selected["permissions"])
        self.write_ledger(ignored.encode())
        self.assertEqual("blocked", json.loads(self.cli("review", "next"))["status"])

    def test_skip_test_files_ambiguous_scopes_and_retries(self):
        for path in ("test_rows.py", "tests/a.py", "spec/test.rb", "src/x.spec.js",
                     "tests.bats", ".github/workflows/ci.yml", "foo_test.go"):
            p = self.root / path
            p.parent.mkdir(parents=True, exist_ok=True)
            if not p.exists():
                p.write_text(SOURCE)
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "tests")
        for entry in ("test_rows.py:4", "tests/a.py:4", "spec/test.rb:4", "src/x.spec.js:4",
                      "tests.bats:4", ".github/workflows/ci.yml:4", "foo_test.go:4"):
            with self.subTest(entry=entry):
                self.write_ledger(SEEDED.replace("reader.py:4", entry).encode())
                self.assertIsNone(json.loads(self.cli("review", "3")).get("ticket"))
                self.assertEqual("blocked", json.loads(self.cli("review", "next"))["status"])


class ProofFixture(Checkout):
    def setUp(self):
        super().setUp()
        self.write_ledger(SEEDED.encode())
        self.proposal = self.base / "single edit.json"
        self.edit()
        self.ticket = json.loads(self.cli("review", "3"))["ticket"]
        self.tmp = self.base / "private checks"
        self.tmp.mkdir()
        self.env.update(TMPDIR=str(self.tmp), EXAMPLE_PRIVATE_VALUE="private-sentinel")
        self.status = self.git("status", "--porcelain")

    def edit(self, old="return parts[:-1]", new=CORRECT.splitlines()[-1].strip()):
        self.proposal.write_text(json.dumps({"old": old, "new": new}))

    def proof(self, *options, check=CHECK, case=CASE, expect=EXPECT, candidate=True, ticket=None, cwd=None):
        extra = ["--edit", str(self.proposal)] if candidate else []
        raw = self.cli("fix", ticket or self.ticket, "--case", case, "--expect", expect,
                       *options, *extra, "--", *check, cwd=cwd)
        self.assertNotIn("private-sentinel", raw)
        result = json.loads(raw)
        self.assertEqual([], result["permissions"])
        self.assertEqual(0, result["background_calls"])
        self.assertEqual([], list(self.tmp.iterdir()))
        if result["status"] != "checks_passed":
            self.assertNotIn("patch", result)
            self.assertFalse(result["verified"])
        return result

    def untouched(self):
        self.assertEqual(SEEDED.encode(), self.ledger.read_bytes())
        self.assertEqual(SOURCE, (self.root / "reader.py").read_text())
        self.assertEqual(self.status, self.git("status", "--porcelain"))

    def commit_inputs(self):
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "test inputs")
        self.ticket = json.loads(self.cli("review", "3"))["ticket"]
        self.status = self.git("status", "--porcelain")

    def instrument(self, body):
        path = self.root / "test_rows.py"
        path.write_text(body + "\n" + path.read_text())
        self.commit_inputs()


class Fix(ProofFixture):
    def test_reproduce_before_edits_then_return_an_applicable_patch_for_review(self):
        probe = self.proof(candidate=False)
        self.assertEqual(("reproduced", 0), (probe["status"], probe["attempts"]))
        self.assertEqual((4, 1), (probe["before"]["total"], probe["before"]["failed"]))
        self.untouched()
        result = self.proof()
        self.assertEqual(("checks_passed", 1, True),
                         (result["status"], result["attempts"], result["verified"]))
        self.assertEqual((4, 0), (result["after"]["total"], result["after"]["failed"]))
        self.assertEqual(self.git("rev-parse", "HEAD").decode().strip(), result["revision"])
        self.assertEqual(CASE, result["case"])
        self.assertIsNone(result["usage"])
        self.git("apply", "--check", "-", stdin=result["patch"].encode())
        self.untouched()
        self.git("apply", "-", stdin=result["patch"].encode())
        self.assertEqual(CORRECT, (self.root / "reader.py").read_text())
        self.assertEqual(0, self.call(*CHECK).returncode)
        self.assertEqual(0, self.call(sys.executable, "-B", "baseline.py").returncode)

    def test_unreproduced_wrong_case_and_extra_red_controls_stop_before_an_attempt(self):
        for case, expect, check in [
            (CASE, "something else", CHECK), ("test_keep", EXPECT, CHECK),
            (CASE, EXPECT, [*CHECK[:-1], "test_rows.Rows.test_empty", "test_rows.Rows.test_empty_record"]),
            (CASE, EXPECT, [*CHECK, "no_such_module"]),
            (CASE, EXPECT, [*CHECK[:-1], CASE]),
        ]:
            with self.subTest(case=case, expect=expect, check=check):
                result = self.proof(check=check, case=case, expect=expect)
                self.assertEqual("blocked", result["status"])
                self.assertEqual(0, result["attempts"])
        self.untouched()

    def test_regressions_invalid_or_unchanged_candidates_never_return_a_patch(self):
        for replacement in (SOURCE, "", "syntax error!", SOURCE.replace("parts[:-1]", "parts")):
            with self.subTest(replacement=replacement):
                self.edit(SOURCE, replacement)
                result = self.proof()
                self.assertEqual("blocked", result["status"])
                self.assertLessEqual(result["attempts"], 1)
        self.untouched()

    def test_one_unambiguous_edit_at_the_reported_line(self):
        for old in ("def rows", "not in the source", "parts", "", " "):
            with self.subTest(old=old):
                self.edit(old, "value")
                result = self.proof()
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
        for text in ("{}", '{"old":"x","new":"y","command":"rerun"}', "null", "x"*65537):
            self.proposal.write_text(text)
            self.assertEqual("blocked", self.proof()["status"])

    def test_same_line_new_meaning_new_branch_or_dirty_index_blocks_even_the_probe(self):
        marker = self.base / "never"
        runner = self.base / "python3"
        runner.write_text(f"#!/bin/sh\ntouch '{marker}'\n")
        runner.chmod(0o700)
        forbidden = [str(runner), *CHECK[1:]]
        for contents in ("# More\n" + SEEDED, SEEDED.replace("three", "four"),
                         SEEDED.rstrip() + " (hold: stop)\n", SEEDED.replace("open", "fixed")):
            self.write_ledger(contents.encode())
            self.assertEqual("blocked", self.proof(check=forbidden)["status"])
        self.write_ledger(SEEDED.encode())
        self.git("update-index", "--chmod=+x", "reader.py")
        self.assertEqual("blocked", self.proof(check=forbidden)["status"])
        self.git("update-index", "--chmod=-x", "reader.py")
        self.git("checkout", "-qb", "different")
        self.assertEqual("blocked", self.proof(check=forbidden)["status"])
        self.assertFalse(marker.exists())

    def test_no_execution_without_explicit_inputs(self):
        for args in ([], ["--case", CASE], ["--case", CASE, "--expect", EXPECT],
                     ["--case", CASE, "--expect", "", "--", *CHECK],
                     ["--edit", "reader.py", "--", *CHECK],
                     ["--case", CASE, "--case", CASE, "--expect", EXPECT, "--", *CHECK]):
            self.reject("fix", self.ticket, *args)
        self.reject("fix", "3", "--case", CASE, "--expect", EXPECT, "--", *CHECK)
        self.reject("fix", self.ticket, "--case", CASE, "--expect", EXPECT, "--",
                    sys.executable, "-c", "print('Lists differ'); exit(1)")
        self.untouched()

class Isolation(ProofFixture):
    def test_proof_cannot_rewrite_the_tests_while_running(self):
        self.proposal.write_text(json.dumps({
            "old": "return parts[:-1]",
            "new": 'open("test_rows.py", "w").close()\n    ' + CORRECT.splitlines()[-1].strip()
        }))
        result = self.proof()
        self.assertEqual("blocked", result["status"])
        self.untouched()

    def test_a_targeted_control_catches_a_plausible_but_incorrect_patch(self):
        (self.root / "contract.py").write_text('''import unittest
from reader import rows
class Contract(unittest.TestCase):
    def test_carriage_return_is_data(self):
        self.assertEqual(rows("A\\rB\\n"), ["A\\rB"])
''')
        self.commit_inputs()
        self.edit(new="return text.splitlines()")
        self.assertEqual("blocked", self.proof(check=[*CHECK, "contract"])["status"])
        self.edit()
        self.assertEqual("checks_passed", self.proof(check=[*CHECK, "contract"])["status"])
        self.untouched()

    def test_separate_clean_committed_copies_and_no_inherited_profile(self):
        self.instrument('''import os
from pathlib import Path
assert not os.getenv("EXAMPLE_PRIVATE_VALUE")
assert os.getenv("FOUND_ISSUES_AUTOFIX") == "off"
assert not Path("untracked.data").exists()
assert not Path(".git").exists()
assert not Path("crumb").exists()
Path("crumb").touch()
home = Path.home()
assert home.is_dir() and not (home / "config").exists()
(home / "config").touch()''')
        (self.root / "untracked.data").touch()
        self.status = self.git("status", "--porcelain")
        self.assertEqual("checks_passed", self.proof()["status"])
        self.untouched()
        self.assertFalse((self.base / "config").exists())

    def test_no_candidate_from_checkout_hardlink_or_symlink(self):
        source = self.base / "changes"
        self.proposal.rename(source)
        self.proposal.symlink_to(source)
        self.assertEqual("blocked", self.proof()["status"])
        self.proposal.unlink()
        os.link(source, self.proposal)
        self.assertEqual("blocked", self.proof()["status"])
        self.proposal = self.root / "prepared.py"
        self.edit()
        self.assertEqual("blocked", self.proof()["status"])

    def test_only_relative_internal_links(self):
        folder = self.root / "templates"
        folder.mkdir()
        (folder / "skills").symlink_to("../reader.py")
        self.commit_inputs()
        self.assertEqual("checks_passed", self.proof()["status"])
        (folder / "outside").symlink_to("../../other")
        self.commit_inputs()
        self.assertEqual("blocked", self.proof()["status"])

    def test_checkout_change_during_run_stops_the_candidate_check(self):
        path = self.root / "reader.py"
        self.instrument(f'from pathlib import Path\nPath({str(path)!r}).write_text("work in progress")')
        result = self.proof()
        self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
        self.assertEqual("work in progress", path.read_text())

    def test_legacy_auto_setting_never_overrides_read_only_policy_or_parallel_lock(self):
        self.git("config", "found-issues.autofix", "true")
        self.git("config", "found-issues.readonly", "true")
        self.assertEqual("blocked", self.proof()["status"])
        self.git("config", "found-issues.readonly", "false")
        lock = os.open(self.root / ".git", os.O_RDONLY)
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            result = self.proof()
            self.assertEqual("blocked", result["status"])
            self.assertIn("active", result["reason"])
        finally:
            os.close(lock)
        self.untouched()

    def test_timeout_and_excessive_output_never_appear_in_a_report(self):
        self.instrument('import time\ntime.sleep(15)')
        result = self.proof("--timeout", "1")
        self.assertIn("timed out", result["reason"])
        self.assertEqual(0, result["attempts"])
        self.instrument('print("private-sentinel" * 50000, flush=True)')
        result = self.proof()
        self.assertIn("512 KiB", result["reason"])
        self.assertEqual(0, result["attempts"])
        self.untouched()

    def test_changed_test_roster_is_not_a_pass_even_if_the_total_matches(self):
        path = self.root / "test_rows.py"
        path.write_text(path.read_text() + '''
if rows("C") == ["C"]:
    Rows.test_different = Rows.test_empty
    del Rows.test_empty
''')
        self.commit_inputs()
        result = self.proof()
        self.assertEqual(("blocked", 1), (result["status"], result["attempts"]))
        self.assertEqual(4, result["after"]["total"])

    def test_the_approved_suite_itself_is_not_an_eligible_change(self):
        (self.root / "checks.py").write_text('''import unittest
class Tests(unittest.TestCase):
    def test_bug(self):
        self.assertEqual(1, 2, "lost a row")
    def test_control(self):
        self.assertTrue(True)
''')
        self.write_ledger(SEEDED.replace("reader.py:4", "checks.py:4").encode())
        self.commit_inputs()
        self.edit("1, 2", "2, 2")
        result = self.proof(check=[*CHECK[:-1], "checks"], case="checks.Tests.test_bug",
                            expect="lost a row")
        self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))

    def test_only_the_relevant_assertion_diagnostic_can_match(self):
        for evidence in ("rows(", "self.assertEqual", "AssertionError:", "FAIL", "Traceback"):
            with self.subTest(evidence=evidence):
                self.assertEqual("blocked", self.proof(expect=evidence)["status"])

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_real_bats_reports_propagate_controls_and_skip(self):
        suite = self.root / "rows check.bats"
        suite.write_text('''@test "keep the last row" {
  grep -Fq 'if parts[-1]' reader.py || { echo 'final record absent'; return 1; }
}
@test "preserve the delimiter" {
  grep -q 'split' reader.py
}
''')
        self.commit_inputs()
        options = dict(case="keep the last row", expect="final record absent",
                       check=["bats", "--tap", suite.name])
        result = self.proof(**options)
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual((2, 1), (result["before"]["total"], result["before"]["failed"]))
        self.untouched()
        suite.write_text(suite.read_text().replace("grep -q 'split'", "skip not-ready\ngrep -q 'split'"))
        self.commit_inputs()
        self.assertEqual("blocked", self.proof(**options)["status"])


class ProofInputs(ProofFixture):
    def test_nested_ledger_diff_applies_from_the_git_root_even_with_user_diff_options(self):
        child = self.root / "sub project"
        child.mkdir()
        for name in ("reader.py", "test_rows.py"):
            shutil.copyfile(self.root / name, child / name)
        (child / ".found-issues.md").write_bytes(SEEDED.encode())
        self.commit_inputs()
        self.git("config", "--global", "diff.context", "0")
        ticket = json.loads(self.cli("review", "3", cwd=child))["ticket"]
        result = self.proof(ticket=ticket, cwd=child)
        self.assertEqual("checks_passed", result["status"], result)
        self.git("apply", "--check", "-", stdin=result["patch"].encode())
        self.git("apply", "-", stdin=result["patch"].encode())
        self.assertEqual(CORRECT, (child / "reader.py").read_text())
        self.assertEqual(SOURCE, (self.root / "reader.py").read_text())

    def test_edits_stored_in_a_sibling_checkout_are_not_temporary(self):
        sibling = self.base / "other"
        sibling.mkdir()
        self.git("init", "-q", cwd=sibling)
        self.proposal = sibling / "edit.json"
        self.edit()
        self.assertEqual("blocked", self.proof()["status"])

    def test_internal_links_resolve_regardless_of_the_order_in_git(self):
        (self.root / "a-link").symlink_to("z-link")
        (self.root / "z-link").symlink_to("reader.py")
        self.commit_inputs()
        self.assertEqual("checks_passed", self.proof()["status"])

    def test_unittest_does_not_take_a_caught_assertion_as_proof(self):
        path = self.root / "test_rows.py"
        s = path.read_text().replace("class Rows", "class CheckFailed(AssertionError): pass\n\nclass Rows")
        start = s.index("        self.assertEqual(")
        end = s.index("\n", start)
        path.write_text(s[:start] + '''        if len(rows("A")) != 1:
            try:
                raise AssertionError("expected three")
            except AssertionError:
                raise CheckFailed("a different problem")''' + s[end:])
        self.commit_inputs()
        self.assertEqual("blocked", self.proof(expect="expected three")["status"])

    def test_unittest_multiline_assertion_and_docstrings(self):
        path = self.root / "test_rows.py"
        s = path.read_text().replace("def test_empty(self):", 'def test_empty(self):\n        """A control."""')
        start = s.index("        self.assertEqual(")
        end = s.index("\n", start)
        path.write_text(s[:start] + '''        """A regression."""
        if len(rows("A")) != 1:
            self.fail("first line\\nlast record dropped")''' + s[end:])
        self.commit_inputs()
        self.assertEqual("checks_passed", self.proof(expect="last record dropped")["status"])

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_bats_stack_continuations_cannot_substitute_for_an_assertion_message(self):
        (self.root / "helper.bash").write_text("miss() { false; }\n")
        (self.root / "expected-diagnostic.bats").write_text('''@test "failure" {
  load helper.bash
  miss
}
@test "control" {
  true
}
''')
        self.commit_inputs()
        result = self.proof(check=["bats", "--tap", "expected-diagnostic.bats"],
                            case="failure", expect="expected-diagnostic", candidate=False)
        self.assertEqual("blocked", result["status"])

    def test_suite_symlink_cannot_hide_a_change_to_an_approved_test(self):
        (self.root / "checks.py").write_text('''import unittest
class Tests(unittest.TestCase):
    def test_bug(self):
        self.assertEqual(1, 2, "lost a row")
    def test_control(self):
        self.assertTrue(True)
''')
        (self.root / "suite.py").symlink_to("checks.py")
        self.write_ledger(SEEDED.replace("reader.py:4", "checks.py:4").encode())
        self.commit_inputs()
        self.edit("1, 2", "2, 2")
        result = self.proof(check=[*CHECK[:-1], "suite"], case="suite.Tests.test_bug",
                            expect="lost a row")
        self.assertEqual("blocked", result["status"])
