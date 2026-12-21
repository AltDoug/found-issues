"""A sandbox may permit one private directory but not the system scratch path."""
import json
import os

from test_fix import CASE, CHECK, EXPECT, ProofFixture
from test_regression import CASE as EXTRA_CASE, CONTROL, DIAGNOSTIC, NEW_TEST


class Workspace(ProofFixture):
    def setUp(self):
        super().setUp()
        self.allowed = self.base / "approved directory"
        self.allowed.mkdir(mode=0o700)
        self.options = ["--scratch", str(self.allowed)]

    def test_one_directory_for_tests_and_patch_with_unusable_host_temp(self):
        # This checkout is never a safe place to unpack another copy.
        self.instrument(f"""import os
from pathlib import Path
for folder in (Path.cwd(), Path(os.environ['HOME']), Path(os.environ['TMPDIR'])):
    assert Path({str(self.allowed)!r}) in folder.resolve().parents""")
        self.env["TMPDIR"] = str(self.root)
        self.assertEqual("blocked", self.proof(candidate=False)["status"])
        self.assertEqual("reproduced", self.proof(*self.options, candidate=False)["status"])
        result = self.proof(*self.options)
        self.assertEqual("checks_passed", result["status"], result)
        self.git("apply", "--check", "-", stdin=result["patch"].encode())
        self.assertEqual([], list(self.allowed.iterdir()))
        self.untouched()

    def test_an_unusable_directory_identifies_a_setup_problem_before_test_execution(self):
        marker = self.base / "executed"
        self.instrument(f'open({str(marker)!r}, "w").close()')
        link = self.base / "link"
        link.symlink_to(self.allowed, target_is_directory=True)
        open_dir = self.base / "public"
        open_dir.mkdir()
        open_dir.chmod(0o755)
        for directory in (self.root, self.root / ".git", self.base / "missing", link,
                          f"{link}/", f"{link}/.", f"{link}/./", open_dir, self.proposal):
            with self.subTest(directory=directory):
                result = self.proof("--scratch", str(directory), candidate=False)
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
                self.assertIn("--scratch", result["reason"])
                self.assertNotIn(str(directory), json.dumps(result))
                self.assertFalse(marker.exists())
        self.assertEqual([], list(self.allowed.iterdir()))

    def test_rejects_duplicate_or_relative_directory_options(self):
        for args in (["--scratch", ".."], self.options * 2):
            self.reject("fix", self.ticket, "--case", CASE, "--expect", EXPECT, *args, "--", *CHECK)

    def test_parent_components_use_the_real_approved_directory(self):
        child = self.base / "child"
        child.mkdir()
        directory = child / ".." / self.allowed.name
        out = self.allowed / "review.patch"
        result = self.proof("--scratch", str(directory), "--patch", str(out))
        self.assertEqual("checks_passed", result["status"], result)
        self.git("apply", "--check", str(out))
        self.untouched()

    def test_no_writes_inside_external_git_metadata_or_bare_projects(self):
        separate = self.base / "metadata"
        self.git("init", "-q", "--separate-git-dir", str(separate))
        bare = self.base / "backup"
        self.git("init", "--bare", "-q", str(bare))
        for folder in (separate, separate / "objects", bare, bare / "refs"):
            with self.subTest(folder=folder):
                folder.chmod(0o700)
                out = folder / "review.patch"
                result = self.proof("--scratch", str(folder), "--patch", str(out))
                self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
                self.assertFalse(out.exists())

    def test_save_exact_bytes_only_after_verification(self):
        out = self.allowed / "for review.patch"
        opts = [*self.options, "--patch", str(out)]
        for args in (opts, ["--edit", str(self.proposal), "--patch", str(out)]):
            self.reject("fix", self.ticket, "--case", CASE, "--expect", EXPECT, *args, "--", *CHECK)
        self.edit(new='return parts[:-1] if parts else []')
        failed = self.proof(*opts)
        self.assertEqual(("blocked", 1), (failed["status"], failed["attempts"]))
        self.assertFalse(out.exists())
        self.edit()
        good = self.proof(*opts)
        self.assertEqual("checks_passed", good["status"], good)
        self.assertEqual(str(out), good["patch_file"])
        self.assertEqual(0o600, out.stat().st_mode & 0o777)
        self.assertEqual(out.read_bytes(), self.proof(*self.options)["patch"].encode())
        self.assertNotIn("patch", good)
        self.git("apply", "--check", str(out))
        self.assertEqual([out], list(self.allowed.iterdir()))
        self.untouched()

    def test_patch_destination_checked_before_tests_and_again_after(self):
        marker = self.base / "executed"
        saved = self.allowed / "existing.patch"
        saved.write_text("keep")
        link = self.allowed / "link.patch"
        link.symlink_to(self.allowed / "absent")
        self.instrument(f'open({str(marker)!r}, "w").close()')
        for dest in (saved, link, self.allowed / "hook.py", self.root / "other.patch",
                     self.allowed / ".." / "out.patch"):
            result = self.proof(*self.options, "--patch", str(dest))
            self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
            self.assertNotIn("patch_file", result)
            self.assertFalse(marker.exists())
        self.assertEqual("keep", saved.read_text())
        self.assertTrue(link.is_symlink())
        self.assertFalse(link.exists())
        late = self.allowed / "late.patch"
        self.instrument(f'from pathlib import Path\nPath({str(late)!r}).write_text("mine")')
        refused = self.proof(*self.options, "--patch", str(late))
        self.assertEqual(("blocked", 1, 0), (refused["status"], refused["attempts"], refused["after"]["failed"]))
        self.assertIn("save the patch", refused["reason"])
        self.assertNotIn("patch_file", refused)
        self.assertEqual("mine", late.read_text())

    def test_equivalent_parent_aliases_work_without_following_an_output_link(self):
        alias = self.base / "alias"
        alias.symlink_to(self.base, target_is_directory=True)
        out = alias / self.allowed.name / "review.patch"
        result = self.proof(*self.options, "--patch", str(out))
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual(str(out), result["patch_file"])
        self.git("apply", "--check", str(out))

    def test_repointed_ancestor_cannot_move_the_next_test_to_an_unapproved_directory(self):
        first, second = self.base / "first", self.base / "second"
        for parent in first, second:
            (parent / "room").mkdir(parents=True, mode=0o700)
        alias = self.base / "current"
        alias.symlink_to(first, target_is_directory=True)
        log = self.base / "locations"
        self.instrument(f"""from pathlib import Path
with Path({str(log)!r}).open('a') as log:
    print(Path.cwd(), file=log)
active = Path({str(alias)!r})
if active.resolve() == Path({str(first)!r}):
    active.unlink()
    active.symlink_to({str(second)!r}, target_is_directory=True)""")
        verdict = self.proof("--scratch", str(alias / "room"))
        self.assertEqual(second, alias.resolve())
        self.assertNotIn(str(second), log.read_text())
        self.assertEqual(("blocked", 0), (verdict["status"], verdict["attempts"]))
        self.assertNotIn("patch_file", verdict)
        self.untouched()

    def test_separate_test_preserves_inputs_and_binds_the_requested_location(self):
        (self.root / "test_rows.py").write_text(CONTROL)
        self.commit_inputs()
        approved = self.allowed / "approved.py"
        approved.write_text(NEW_TEST)
        options = ["--regression", str(approved)]
        fields = dict(case=EXTRA_CASE, expect=DIAGNOSTIC)
        first = self.proof(*self.options, *options, candidate=False, **fields)
        self.assertEqual("reproduced", first["status"], first)
        edit = dict(json.loads(self.proposal.read_text()), proof=first["proof"])
        self.proposal = self.allowed / "edit.json"
        self.proposal.write_text(json.dumps(edit))
        other = self.proof("--scratch", str(self.base), *options, **fields)
        self.assertEqual(("blocked", 0), (other["status"], other["attempts"]))
        self.assertNotIn("before", other)
        result = self.proof(*self.options, *options, **fields)
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual(NEW_TEST, approved.read_text())
        self.assertEqual(edit, json.loads(self.proposal.read_text()))
        self.assertEqual({"approved.py", "edit.json"}, set(os.listdir(self.allowed)))
        self.allowed.rename(self.base / "original")
        self.allowed.mkdir(mode=0o700)
        self.proposal.write_text(json.dumps(edit))
        approved.write_text(NEW_TEST)
        moved = self.proof(*self.options, *options, **fields)
        self.assertEqual(("blocked", 0), (moved["status"], moved["attempts"]))
        self.assertNotIn("before", moved)
        self.untouched()
