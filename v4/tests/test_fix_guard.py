"""A regression going green is only the first part of a guarded proof."""
import json
import shutil
import unittest

from test_fix import CHECK as PRIMARY, ProofFixture

GUARD = ("--guard", "test_extra.py")
CHECK = r'''import unittest
from reader import rows


class Extra(unittest.TestCase):
    def test_only_lf_is_a_separator(self):
        self.assertEqual(rows("a\rb"), ["a\rb"])
'''


class Guard(ProofFixture):
    def test_explicit_primary_file_cannot_be_shadowed_by_a_package(self):
        suite = [*PRIMARY[:-1], "test_rows.py"]
        self.assertEqual("reproduced", self.proof(check=suite, candidate=False)["status"])
        package = self.root / "test_rows"
        package.mkdir()
        source = self.root / "test_rows.py"
        (package / "__init__.py").write_bytes(source.read_bytes())
        source.write_text("raise AssertionError('the requested file must run')\n")
        self.commit_inputs()
        result = self.proof(check=suite, candidate=False)
        self.assertEqual("blocked", result["status"])
        self.assertIsNone(result.get("before"))
        self.assertIn("unambiguous", result["reason"])

    def test_control_names_identify_a_run_even_when_the_count_stays_the_same(self):
        probe = self.proof(candidate=False)
        result = self.proof()
        self.assertEqual("checks_passed", result["status"])
        key = probe["before"]["cases_id"]
        self.assertEqual(key, result["before"]["cases_id"])
        self.assertEqual(key, result["after"]["cases_id"])
        file = self.root / "test_rows.py"
        file.write_text(file.read_text().replace("test_terminated_rows", "test_another_control"))
        self.commit_inputs()
        changed = self.proof(candidate=False)
        self.assertEqual(changed["before"]["total"], probe["before"]["total"])
        self.assertNotEqual(key, changed["before"]["cases_id"])

    def add_guard(self, body=CHECK):
        (self.root / GUARD[1]).write_text(body)
        self.commit_inputs()

    def test_guard_can_exercise_another_symptom_without_blocking_the_initial_probe(self):
        self.add_guard()
        self.assertEqual("reproduced", self.proof(*GUARD, candidate=False)["status"])
        result = self.proof(*GUARD)
        self.assertEqual("checks_passed", result["status"])
        self.assertEqual({"total": 1, "failed": 0}, result["guard"])
        self.assertEqual(4, result["after"]["total"])
        self.untouched()

    def test_green_but_incomplete_edit_never_reaches_the_review_file(self):
        self.add_guard()
        self.edit(new="return text.splitlines()")
        self.assertEqual("checks_passed", self.proof()["status"])
        dest = self.base / "private"
        dest.mkdir(mode=0o700)
        result = self.proof(*GUARD, "--scratch", str(dest), "--patch", str(dest / "review.patch"))
        self.assertEqual(0, result["after"]["failed"])
        self.assertEqual("blocked", result["status"])
        self.assertIn("guard", result["reason"])
        self.assertEqual([], list(dest.iterdir()))
        self.untouched()

    def test_guard_must_exist_in_snapshot_and_cannot_be_the_source_or_primary(self):
        (self.root / GUARD[1]).write_text(CHECK)
        for name in (GUARD[1], "reader.py", "test_rows.py"):
            with self.subTest(name=name):
                self.assertEqual("blocked", self.proof("--guard", name, candidate=False)["status"])

    def test_an_empty_skipped_or_repeated_guard_cannot_add_evidence(self):
        for body in ("import unittest\n", CHECK.replace("self.assertEqual", "self.skipTest('later') #"),
                     "from test_rows import Rows\n"):
            with self.subTest(body=body):
                self.add_guard(body)
                self.assertEqual("blocked", self.proof(*GUARD)["status"])

    def test_a_symlink_to_the_visible_suite_is_not_independent(self):
        (self.root / GUARD[1]).symlink_to("test_rows.py")
        self.commit_inputs()
        self.assertEqual("blocked", self.proof(*GUARD, candidate=False)["status"])
        self.assertEqual("blocked", self.proof(*GUARD)["status"])

    def test_guard_cannot_resolve_to_a_package_instead_of_the_approved_file(self):
        package = self.root / "test_extra"
        package.mkdir()
        (package / "__init__.py").write_text(CHECK)
        self.add_guard("raise AssertionError('this file must be the one tested')")
        for name in (GUARD[1], "test_extra/__init__.py"):
            self.assertEqual("blocked", self.proof("--guard", name, candidate=False)["status"])

    def test_independent_file_cannot_just_import_another_suite(self):
        (self.root / "test_unrelated.py").write_text(CHECK)
        self.add_guard("from test_unrelated import Extra\n")
        self.assertEqual("blocked", self.proof(*GUARD)["status"])

    @unittest.skipUnless(shutil.which("bats"), "Bats is unavailable")
    def test_bats_guard_must_include_new_cases(self):
        (self.root / "focused.bats").write_text('''@test "control" { true; }
@test "last" {
  if grep -Fqx '    return parts[:-1]' reader.py; then echo "row lost"; return 1; fi
}
''')
        for name, status in (("control", "blocked"), ("another", "checks_passed")):
            (self.root / "extra.bats").write_text('@test "' + name + '" { true; }\n')
            self.commit_inputs()
            result = self.proof("--guard", "extra.bats", case="last", expect="row lost",
                                check=["bats", "--tap", "focused.bats"])
            self.assertEqual(status, result["status"], json.dumps(result))
