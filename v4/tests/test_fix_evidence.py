"""Counterexamples to a passing exit code or a matching failure message."""
import shutil
import unittest

from examples import SEEDED, SOURCE
from test_fix import CORRECT, ProofFixture


class Evidence(ProofFixture):
    def test_unittest_setup_and_teardown_are_not_the_test(self):
        for step in ("setUp", "tearDown"):
            with self.subTest(step=step):
                (self.root / "test_rows.py").write_text(f'''import unittest
from reader import rows

class Rows(unittest.TestCase):
    def {step}(self):
        if self._testMethodName == "test_keep_unterminated_row" and not rows("A"):
            self.fail("last record dropped")

    def test_keep_unterminated_row(self):
        pass

    def test_control(self):
        pass
''')
                self.commit_inputs()
                result = self.proof(expect="last record dropped")
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))

    def test_only_the_final_assertion_in_a_chain_is_evidence(self):
        (self.root / "test_rows.py").write_text('''import unittest
from reader import rows

class Rows(unittest.TestCase):
    def test_keep_unterminated_row(self):
        try:
            self.assertEqual(rows("A")[0], "A")
        except IndexError:
            self.fail("last record dropped")

    def test_control(self):
        self.assertEqual(rows("A\\n"), ["A"])
''')
        self.commit_inputs()
        self.assertEqual("blocked", self.proof(expect="list index out of range")["status"])
        result = self.proof(expect="last record dropped")
        self.assertEqual("checks_passed", result["status"], result)

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_bats_progress_output_is_not_an_assertion_diagnostic(self):
        (self.root / "rows.bats").write_text('''setup() {
    echo "checking last record dropped"
}
@test "regression" {
    grep -Fq 'if parts[-1]' reader.py
    grep -q "split" reader.py || { echo "last record dropped"; return 1; }
}
@test "control" {
    true
}
''')
        self.commit_inputs()
        result = self.proof(check=["bats", "--tap", "rows.bats"], case="regression",
                            expect="last record dropped")
        self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_bats_setup_and_teardown_are_not_the_test(self):
        for step in ("setup", "teardown"):
            with self.subTest(step=step):
                (self.root / "rows.bats").write_text(step + '''() {
    if [[ "$BATS_TEST_DESCRIPTION" = "regression" ]] && ! grep -Fq 'if parts[-1]' reader.py; then
        echo "not evidence"
        return 1
    fi
}
@test "regression" {
    true
}
@test "control" {
    true
}
''')
                self.commit_inputs()
                result = self.proof(check=["bats", "--tap", "rows.bats"], case="regression",
                                    expect="not evidence")
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))

    def test_disconnected_edits_cannot_cover_an_untouched_line_or_hide_a_second_fix(self):
        for line, gap in ((13, 16), (4, 16), (4, 1)):
            with self.subTest(line=line, gap=gap):
                source = SOURCE + "\n" * gap + "OTHER = 0\n"
                (self.root / "reader.py").write_text(source)
                self.write_ledger(SEEDED.replace("reader.py:4", f"reader.py:{line}").encode())
                self.commit_inputs()
                self.edit(source, CORRECT + "\n" * gap + "OTHER = 1\n")
                result = self.proof()
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
                self.assertIn("contiguous", result["reason"])
                self.assertIsNone(result.get("before"))

    def test_invalid_edit_never_starts_the_runner(self):
        marker = self.base / "runner started"
        self.instrument(f"from pathlib import Path\nPath({str(marker)!r}).touch()")
        self.edit("not in file", "unused")
        self.assertEqual("blocked", self.proof()["status"])
        self.assertFalse(marker.exists())

    def test_user_line_ending_preferences_cannot_change_the_tested_bytes(self):
        self.git("config", "--global", "core.autocrlf", "input")
        proposed = CORRECT.rstrip("\n") + "\r\n"
        tests = self.root / "test_rows.py"
        tests.write_text(tests.read_text().replace("class Rows(unittest.TestCase):", f'''
class Rows(unittest.TestCase):
    def test_exact_bytes(self):
        from pathlib import Path
        expected = {proposed.encode()!r} if rows("A") else {SOURCE.encode()!r}
        self.assertEqual(Path("reader.py").read_bytes(), expected)
'''))
        self.commit_inputs()
        self.edit(SOURCE, proposed)
        result = self.proof()
        self.assertEqual("checks_passed", result["status"], result)
        self.git("-c", "core.autocrlf=false", "apply", "-", stdin=result["patch"].encode())
        self.assertEqual(proposed.encode(), (self.root / "reader.py").read_bytes())

    def test_patch_has_context_even_if_global_git_options_remove_it(self):
        extra = "\nOTHER = 0\n"
        (self.root / "reader.py").write_text(SOURCE + extra)
        self.commit_inputs()
        self.env["GIT_DIFF_OPTS"] = "--unified=0"
        result = self.proof()
        self.assertEqual("checks_passed", result["status"], result)
        self.git("apply", "-", stdin=result["patch"].encode())
        self.assertEqual(CORRECT + extra, (self.root / "reader.py").read_text())
