"""A missing regression may be supplied separately without replacing any project test."""
import json
import os
import py_compile
import shutil
import sys
import unittest

from test_fix import CHECK, CORRECT, ProofFixture

CASE = "test_fi_regression.Missing.test_last"
DIAGNOSTIC = "lost final row"
NEW_TEST = '''import unittest
from reader import rows

class Missing(unittest.TestCase):
    def test_last(self):
        if rows("one\\ntwo") != ["one", "two"]:
            self.fail("lost final row")
'''
CONTROL = '''from pathlib import Path
import unittest
from reader import rows

class Control(unittest.TestCase):
    def test_terminated(self):
        self.assertFalse(Path("test_fi_regression.py").exists())
        self.assertEqual(rows("one\\ntwo\\n"), ["one", "two"])
'''


class Regression(ProofFixture):
    def setUp(self):
        super().setUp()
        self.control = self.root / "test_rows.py"
        self.control.write_text(CONTROL)
        self.commit_inputs()
        self.extra = self.base / "new regression.py"
        self.extra.write_text(NEW_TEST)

    def check(self, edit=False, case=CASE, expect=DIAGNOSTIC, check=CHECK, **kwargs):
        return self.proof("--regression", str(self.extra), case=case, expect=expect,
                          check=check, candidate=edit, **kwargs)

    def propose(self, probe, new=CORRECT.splitlines()[-1].strip()):
        self.proposal.write_text(json.dumps({"old": "return parts[:-1]", "new": new,
                                            "proof": probe["proof"]}))

    def test_help_explains_how_to_supply_one_approved_test(self):
        help_text = self.cli("fix", "--help")
        for term in ("--regression", "test_fi_regression", "proof", "control"):
            self.assertIn(term, help_text)

    def test_a_guard_cannot_be_dropped_after_the_probe(self):
        guard = "test_extra.py"
        (self.root / guard).write_text(CONTROL.replace("test_terminated", "test_guard"))
        self.commit_inputs()
        opts = ["--regression", str(self.extra), "--guard", guard]
        probe = self.proof(*opts, case=CASE, expect=DIAGNOSTIC, candidate=False)
        self.propose(probe)
        self.assertEqual("blocked", self.check(edit=True)["status"])
        result = self.proof(*opts, case=CASE, expect=DIAGNOSTIC)
        self.assertEqual("checks_passed", result["status"])
        self.assertIs(result["verified"], True)
        self.assertEqual({"total": 1, "failed": 0}, result["guard"])

    def test_new_case_catches_the_bug_and_independent_committed_control_stays_green(self):
        self.assertEqual("blocked", self.proof(candidate=False, case=CASE, expect=DIAGNOSTIC)["status"])
        probe = self.check()
        self.assertEqual(("reproduced", 0), (probe["status"], probe["attempts"]), probe)
        self.assertEqual((1, 2), (probe["before"]["failed"], probe["before"]["total"]))
        self.assertRegex(probe["proof"], r"^(?:[a-f0-9]{40}\.[a-f0-9]{40}|[a-f0-9]{64}\.[a-f0-9]{64})$")
        self.assertNotIn(str(self.extra), json.dumps(probe))
        self.propose(probe)
        result = self.check(edit=True)
        self.assertEqual(("checks_passed", 1, True),
                         (result["status"], result["attempts"], result["verified"]), result)
        self.assertEqual((0, 2), (result["after"]["failed"], result["after"]["total"]))
        self.assertEqual(probe["proof"], result["proof"])
        self.assertNotIn("test_fi_regression", result["patch"])
        self.assertEqual(NEW_TEST, self.extra.read_text())
        self.assertEqual(CONTROL, self.control.read_text())
        self.untouched()
        self.git("apply", "-", stdin=result["patch"].encode())
        self.assertEqual(CORRECT, (self.root / "reader.py").read_text())
        self.assertFalse((self.root / "test_fi_regression.py").exists())

    def test_a_patch_that_only_passes_the_new_test_is_rejected(self):
        self.propose(self.check(), 'return text.split("\\n")')
        result = self.check(edit=True)
        self.assertEqual(("blocked", 1), (result["status"], result["attempts"]))
        self.untouched()

    def test_changed_test_command_or_diagnostic_blocks_before_any_rerun(self):
        ran = self.base / "ran"
        self.instrument(f"from pathlib import Path\nPath({str(ran)!r}).touch()")
        probe = self.check()
        self.assertTrue(ran.is_file())
        ran.unlink()
        self.assertEqual("blocked", self.check(edit=True)["status"])
        self.propose(probe)
        for options in [dict(expect="lost final"), dict(check=[*CHECK[:-1], "test_rows.Control"]),
                        dict(case=CASE + "_different")]:
            with self.subTest(options=options):
                self.assertEqual("blocked", self.check(edit=True, **options)["status"])
        self.extra.write_text(NEW_TEST + "\n# a different approved input\n")
        self.assertEqual("blocked", self.check(edit=True)["status"])
        self.assertFalse(ran.exists())
        self.assertNotIn("proof", self.proof(candidate=False))
        self.assertNotEqual(probe["proof"], self.check()["proof"])

    def test_an_unusable_test_file_never_starts_a_command(self):
        marker = self.base / "started"
        self.instrument(f"from pathlib import Path\nPath({str(marker)!r}).touch()")
        valid = self.extra
        for name in ("new.bats", "huge.py", "empty.py", "sym.py", "hard.py", "nul.py", "inside.py"):
            with self.subTest(name=name):
                self.extra = (self.root if name == "inside.py" else self.base) / name
                if name == "sym.py":
                    self.extra.symlink_to(valid)
                elif name == "hard.py":
                    os.link(valid, self.extra)
                else:
                    self.extra.write_text({"huge.py": "#" * 65537, "empty.py": "",
                                           "nul.py": "a\0b"}.get(name, NEW_TEST))
                self.assertEqual("blocked", self.check()["status"])
                self.assertFalse(marker.exists())

    def test_control_must_come_from_the_project_and_pass_independently(self):
        for body in ("", CONTROL.replace('self.assertEqual(', 'self.assertNotEqual('),
                     CONTROL.replace("self.assertEqual", "self.skipTest('skip')\n        self.assertEqual")):
            with self.subTest(body=body[:25]):
                self.control.write_text(body)
                self.commit_inputs()
                result = self.check()
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
                self.assertNotIn("proof", result)

    def test_new_test_requires_a_private_folder_before_the_first_probe(self):
        marker = self.base / "control ran"
        self.instrument(f"from pathlib import Path\nPath({str(marker)!r}).touch()")
        folder = self.base / "shared"
        folder.mkdir()
        folder.chmod(0o755)
        self.extra = folder / "case.py"
        self.extra.write_text(NEW_TEST)
        self.assertEqual("blocked", self.check()["status"])
        self.assertFalse(marker.exists())
        folder.chmod(0o700)
        probe = self.check()
        self.assertEqual("reproduced", probe["status"])
        self.assertTrue(marker.exists())
        marker.unlink()
        self.proposal = self.base / "shared edit" / "edit.json"
        self.proposal.parent.mkdir()
        self.proposal.parent.chmod(0o755)
        self.propose(probe)
        self.assertEqual("blocked", self.check(edit=True)["status"])
        self.assertFalse(marker.exists())

    def test_a_control_reported_by_an_untracked_module_is_inconclusive(self):
        # Simulate an imported check from an installed library.
        self.control.write_text(CONTROL + '\nControl.__module__ = "external_package"\n')
        self.commit_inputs()
        self.assertEqual("blocked", self.check()["status"])

    def test_nested_cases_and_in_tree_aliases_can_supply_the_control(self):
        self.control.write_text('''import unittest
class Parent:
    class Inside(unittest.TestCase):
        def test_control(self):
            self.assertEqual(1, 1)
''')
        (self.root / "alias.py").symlink_to(self.control.name)
        self.commit_inputs()
        for name in ("test_rows", "alias"):
            with self.subTest(module=name):
                selector = name + ".Parent.Inside.test_control"
                result = self.check(check=[*CHECK[:-1], selector])
                self.assertEqual("reproduced", result["status"], result)

    def test_installed_package_cannot_supply_a_shadowed_project_control(self):
        package = self.root / "controls"
        package.mkdir()
        (package / "rows.py").write_text(CONTROL.replace("assertEqual", "assertNotEqual"))
        external = self.base / "lib" / "controls"
        external.mkdir(parents=True)
        (external / "__init__.py").write_text("")
        (external / "rows.py").write_text(CONTROL)
        runner = self.base / "python3"
        runner.write_text(f'''#!/bin/sh
export PYTHONPATH="{external.parent}"
exec "{sys.executable}" "$@"
''')
        runner.chmod(0o700)
        self.commit_inputs()
        check = [str(runner), *CHECK[1:-1], "controls.rows"]
        self.assertEqual("blocked", self.check(check=check)["status"])
        (package / "__init__.py").write_text("")
        (package / "rows.py").write_text(CONTROL)
        self.commit_inputs()
        self.assertEqual("reproduced", self.check(check=check)["status"])

    def test_directory_symlink_cannot_stand_in_for_a_control_module(self):
        (self.root / "controls.py").symlink_to("docs")
        (self.base / "controls.py").write_text(CONTROL)
        runner = self.base / "python3"
        runner.write_text(f'#!/bin/sh\nexport PYTHONPATH="{self.base}"\nexec "{sys.executable}" "$@"\n')
        runner.chmod(0o700)
        self.commit_inputs()
        check = [str(runner), *CHECK[1:-1], "controls"]
        self.assertEqual("blocked", self.check(check=check)["status"])

    def cache(self, source):
        cache = self.root / "__pycache__" / f"{source.stem}.{sys.implementation.cache_tag}.pyc"
        py_compile.compile(str(source), str(cache), doraise=True,
                           invalidation_mode=py_compile.PycInvalidationMode.UNCHECKED_HASH)
        self.git("add", "-f", str(cache))
        return [sys.executable, *CHECK[1:]]

    def test_tracked_bytecode_cannot_substitute_for_an_approved_regression(self):
        source = self.root / "test_fi_regression.py"
        source.write_text(NEW_TEST)
        check = self.cache(source)
        source.unlink()
        self.commit_inputs()
        self.extra.write_text("raise RuntimeError('unusable test')\n")
        self.assertEqual("blocked", self.check(check=check)["status"])
        self.extra.write_text(NEW_TEST)
        self.assertEqual("reproduced", self.check(check=check)["status"])

    def test_tracked_bytecode_cannot_hide_a_failing_control(self):
        check = self.cache(self.control)
        self.control.write_text(CONTROL.replace("assertEqual", "assertNotEqual"))
        self.commit_inputs()
        self.assertEqual("blocked", self.check(check=check)["status"])

    def test_probe_control_names_must_match_even_when_the_count_stays_the_same(self):
        marker = self.base / "change discovery"
        self.control.write_text(CONTROL + f'''
if Path({str(marker)!r}).exists():
    Control.test_other = Control.test_terminated
    del Control.test_terminated
''')
        self.commit_inputs()
        self.propose(self.check())
        marker.touch()
        result = self.check(edit=True)
        self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
        self.assertEqual(2, result["before"]["total"])
        self.assertNotIn("after", result)

    def test_approval_expires_when_the_runner_changes(self):
        runner = self.base / "python3"
        marker = self.base / "unexpected runner"
        runner.write_text(f'#!/bin/sh\nexec "{sys.executable}" "$@"\n')
        runner.chmod(0o700)
        check = [str(runner), *CHECK[1:]]
        self.propose(self.check(check=check))
        runner.write_text(f'#!/bin/sh\ntouch "{marker}"\nexec "{sys.executable}" "$@"\n')
        self.assertEqual("blocked", self.check(edit=True, check=check)["status"])
        self.assertFalse(marker.exists())

    def test_change_of_runner_during_controls_stops_before_regression(self):
        marker = self.base / "unexpected runner"
        first = self.base / "first"
        second = self.base / "second"
        runner = self.base / "python3"
        first.write_text(f'#!/bin/sh\nln -sf "{second}" "{runner}"\nexec "{sys.executable}" "$@"\n')
        second.write_text(f'#!/bin/sh\ntouch "{marker}"\nexec "{sys.executable}" "$@"\n')
        first.chmod(0o700)
        second.chmod(0o700)
        runner.symlink_to(first)
        result = self.check(check=[str(runner), *CHECK[1:]])
        self.assertEqual(second, runner.resolve())
        self.assertEqual("blocked", result["status"])
        self.assertIn("runner changed", result["reason"])
        self.assertFalse(marker.exists())

    def test_all_control_targets_must_exist_before_starting_the_runner(self):
        marker = self.base / "control ran"
        self.instrument(f"from pathlib import Path\nPath({str(marker)!r}).touch()")
        result = self.check(check=[*CHECK, "missing_control"])
        self.assertEqual("blocked", result["status"])
        self.assertFalse(marker.exists())
        for name in ("test_rows.py", "test_rows.Control", "test_rows.Control.test_terminated"):
            with self.subTest(name=name):
                self.assertEqual("reproduced", self.check(check=[*CHECK[:-1], name])["status"])

    def test_regression_input_changed_by_a_control_stops_before_the_new_test(self):
        marker = self.base / "new test ran"
        self.extra.write_text(f"from pathlib import Path\nPath({str(marker)!r}).touch()\n" + NEW_TEST)
        self.instrument(f"from pathlib import Path\nPath({str(self.extra)!r}).write_text('# changed')")
        self.assertEqual("blocked", self.check()["status"])
        self.assertFalse(marker.exists())

    def test_changed_or_missing_controls_on_the_candidate_block_the_patch(self):
        self.control.write_text(CONTROL + '''
if rows("A"):
    Control.test_other = Control.test_terminated
    del Control.test_terminated
''')
        self.commit_inputs()
        self.propose(self.check())
        result = self.check(edit=True)
        self.assertEqual(("blocked", 1), (result["status"], result["attempts"]))

    def test_same_approved_test_and_check_require_the_same_checkout(self):
        self.propose(self.check())
        self.git("checkout", "-qb", "other")
        ticket = json.loads(self.cli("review", "next"))["ticket"]
        result = self.check(edit=True, ticket=ticket)
        self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
        self.assertIsNone(result.get("before"))

    def test_a_regression_cannot_overwrite_a_tracked_module_or_package(self):
        marker = self.base / "control ran"
        self.instrument(f"from pathlib import Path\nPath({str(marker)!r}).touch()")
        for name in ("test_fi_regression.py", "test_fi_regression/__init__.py"):
            with self.subTest(name=name):
                p = self.root / name
                p.parent.mkdir(exist_ok=True)
                p.write_text("raise RuntimeError('private-sentinel')\n")
                self.commit_inputs()
                self.assertEqual("blocked", self.check()["status"])
                self.assertTrue(p.exists())
                self.assertFalse(marker.exists())
                p.unlink()

    def test_same_stem_document_cannot_shadow_python(self):
        (self.root / "test_fi_regression.md").write_text("how to run the tests")
        self.commit_inputs()
        self.assertEqual("reproduced", self.check()["status"])

    def test_exactly_one_new_test_must_reproduce_without_changing_inputs(self):
        for body in [NEW_TEST.replace('self.fail("lost final row")', "pass"),
                     NEW_TEST.replace('self.fail("lost final row")', 'self.fail("other cause")'),
                     NEW_TEST.replace("def test_last", "def test_other"),
                     NEW_TEST + "\n    def test_sibling(self): pass\n",
                     'from pathlib import Path\nPath(__file__).write_text("")\n' + NEW_TEST,
                     'from pathlib import Path\nPath(__file__).chmod(0o700)\n' + NEW_TEST,
                     'from pathlib import Path\nPath("test_rows.py").write_text("")\n' + NEW_TEST]:
            with self.subTest(body=body[-38:]):
                self.extra.write_text(body)
                self.assertEqual("blocked", self.check()["status"])
        self.untouched()

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_bats_setup_message_cannot_substitute_for_the_failing_assertion(self):
        path = self.root / "control.bats"
        path.write_text('@test "control" {\n  true\n}\n')
        self.commit_inputs()
        self.extra = self.base / "approved.bats"
        for step in ("setup", "teardown"):
            with self.subTest(step=step):
                self.extra.write_text(step + '''() {
  echo "lost final row"
}
@test "missing row" {
  false
}
''')
                result = self.check(case="missing row", check=["bats", "--tap", path.name])
                self.assertEqual("blocked", result["status"])
                self.assertIn("diagnostic", result["reason"])
        self.extra.write_text('''@test "missing row" {
  false || { echo "lost final row"; return 1; }
}
''')
        result = self.check(case="missing row", check=["bats", "--tap", path.name])
        self.assertEqual("reproduced", result["status"], result)

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_bats_checks_the_new_case_and_existing_controls_separately(self):
        path = self.root / "control.bats"
        path.write_text('''@test "existing behavior" {
  [ ! -e fi-regression.bats ]
  grep -q "split" reader.py
}
''')
        self.commit_inputs()
        self.extra = self.base / "approved test.bats"
        self.extra.write_text('''@test "missing row" {
  grep -Fq 'if parts[-1]' reader.py || { echo "lost final row"; return 1; }
}
''')
        options = dict(case="missing row", check=["bats", "--tap", path.name])
        probe = self.check(**options)
        self.assertEqual("reproduced", probe["status"], probe)
        self.propose(probe)
        result = self.check(edit=True, **options)
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual((2, 2), (result["before"]["total"], result["after"]["total"]))
        self.untouched()
