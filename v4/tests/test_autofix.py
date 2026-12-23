"""The opt-in fixer from the report to the pull request, with stand-in models and a local remote."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import unittest

from examples import SOURCE
from stand_ins import Record, install
from test_tracking import BIN, Checkout

TESTS = '''import unittest
from reader import rows


class Rows(unittest.TestCase):
    def test_terminated_rows(self):
        self.assertEqual(rows("A\\nB\\n"), ["A", "B"])

    def test_empty(self):
        self.assertEqual(rows(""), [])


if __name__ == "__main__":
    unittest.main()
'''
ENTRY = "- [open] 2026-12-21 reader.py:4 — rows() drops the last row when the text has no final line break"
OTHER = "- [open] 2026-12-21 display.py:2 — label() says Rows for a single row"
OLD, RIGHT = "    return parts[:-1]\n", "    return parts[:-1] if not parts[-1] else parts\n"
FIX = dict(edits=[dict(old=OLD, new=RIGHT)])
# Keeps the last row, and with it the empty one after a final line break.
CARELESS = dict(edits=[dict(old=OLD, new="    return parts\n")])
# Passes the new test and the existing ones, but breaks a blank row.
PARTIAL = dict(edits=[dict(old=OLD, new="    return [p for p in parts if p]\n")])
ACCEPT = dict(verdict="accept", input="", why="", name="", code="", place="")


def case(name, kind, text, rows, place="Rows"):
    return dict(name=name, kind=kind, place=place,
                code=f"def {name}(self):\n    self.assertEqual(rows({text!r}), {rows!r})")


CASES = [case("test_open_end", "reported", "A\nB", ["A", "B"]), case("test_one_row", "related", "A", ["A"]),
         case("test_two_rows", "keeps", "A\nB\n", ["A", "B"])]
WRITTEN = dict(cases=CASES, question="")
BLANK = dict(verdict="reject", input="A blank row", why="It has to stay, but it disappears.",
             name="test_blank_row", place="Rows",
             code="def test_blank_row(self):\n    self.assertEqual(rows('A\\n\\nB\\n'), ['A', '', 'B'])")


def sandboxed():
    probe = (["/usr/bin/sandbox-exec", "-p", "(version 1)(allow default)", "/usr/bin/true"] if sys.platform == "darwin"
             else [shutil.which("bwrap") or "bwrap", "--unshare-all", "--ro-bind", "/", "/", "true"])
    try:
        return subprocess.run(probe, capture_output=True).returncode == 0
    except OSError:
        return False


READY = sandboxed()
if os.environ.get("FI_REQUIRE_SANDBOX") and not READY:
    raise SystemExit("The sandbox has to work on this machine.")


class Clone(Checkout):
    def setUp(self):
        super().setUp()
        (self.root / "test_rows.py").write_text(TESTS)
        self.write_ledger(f"# Found issues\n\n{ENTRY}\n{OTHER}\n".encode())
        self.tools = self.base / "tools"
        install(self.tools)
        self.seen = Record(self.tools)
        self.remote = self.base / "remote.git"
        self.env.update(PATH=f"{self.tools}:{self.env['PATH']}", GIT_CONFIG_GLOBAL=str(self.base / "gitconfig"))
        for key, value in (("user.name", "Fixture"), ("user.email", "test@example.org"),
                           (f"url.{self.remote}.insteadOf", "https://github.com/example/project.git")):
            self.git("config", "--global", key, value)
        self.git("add", ".")
        self.git("commit", "-qm", "project")
        self.git("branch", "-M", "main")
        self.git("init", "-q", "--bare", "-b", "main", str(self.remote))
        self.git("remote", "add", "origin", "https://github.com/example/project.git")
        self.git("push", "-q", "origin", "main")
        self.git("fetch", "-q", "origin")
        self.git("remote", "set-head", "origin", "main")

    def agree(self, *options):
        return self.cli("autofix", "on", *options, "--agree")

    def fix(self, *options, number="3", **answers):
        self.seen.prepare(checkout=str(self.root), **answers)
        done = subprocess.run([BIN, "autofix", "run", number, *options], cwd=self.root, env=self.env,
                              capture_output=True, text=True, timeout=180)
        self.assertEqual(0, done.returncode, done.stderr)
        self.steps = done.stderr
        return json.loads(done.stdout)

    def branches(self):
        return self.git("ls-remote", "--heads", "origin").decode().split()[1::2]


class Agreement(Clone):
    def test_nothing_runs_before_the_user_accepts_the_terms(self):
        self.assertIn("off in this clone", self.cli("autofix"))
        self.assertIn("off in this clone", self.fix()["reason"])
        terms = self.cli("autofix", "on")
        for part in ("example/project", "OpenAI", "Never merges", "Up to 3 a day", "--agree"):
            self.assertIn(part, terms)
        self.assertIn("off in this clone", self.cli("autofix"))
        self.assertEqual([], self.seen["codex"])
        self.assertIn("are on in this clone", self.agree())
        self.assertIn("are on in this clone", self.cli("autofix"))
        for status in (self.cli(), self.cli("doctor")):
            self.assertIn("Pull requests on request", status)
        self.assertIn("off in this clone", self.cli("autofix", "off"))
        for status in (self.cli(), self.cli("doctor")):
            self.assertIn("Tracking only. No automatic fixes or merges.", status)
        self.assertIn("off in this clone", self.cli("autofix"))

    def test_the_agreement_belongs_to_one_clone_one_destination_and_its_models(self):
        self.agree()
        linked, copy = self.base / "linked", self.base / "copy"
        self.git("worktree", "add", "-q", str(linked))
        self.assertIn("are on", self.cli("autofix", cwd=linked))
        self.git("clone", "-q", str(self.remote), str(copy))
        self.git("remote", "set-url", "origin", "https://github.com/example/project.git", cwd=copy)
        self.assertIn("are off", self.cli("autofix", cwd=copy))
        self.git("config", "found-issues.v4autofix-critic", "another-model")
        self.assertIn("are off", self.cli("autofix"))
        self.agree()
        self.git("remote", "set-url", "origin", "https://github.com/someone/else.git")
        self.assertIn("are off", self.cli("autofix"))

    def test_an_active_3x_worker_a_read_only_clone_or_a_strange_model_is_refused(self):
        self.git("config", "found-issues.autofix", "true")
        self.assertIn("3.x still fixes and merges", self.reject("autofix", "on", "--agree"))
        self.git("config", "--unset", "found-issues.autofix")
        for options in (("--editor", "-c"), ("--editor", "a b"), ("--daily", "0"), ("--with", "other"), ("--daily",)):
            self.reject("autofix", "on", *options, "--agree")
        self.git("config", "found-issues.readonly", "true")
        self.assertIn("read-only", self.reject("autofix", "on", "--agree"))


@unittest.skipUnless(READY, "no working sandbox here")
class Fixing(Clone):
    def setUp(self):
        super().setUp()
        self.agree()

    def test_a_signed_off_fix_becomes_one_pull_request_and_the_checkout_stays_as_it_was(self):
        (self.root / "notes.txt").write_text("mine")
        before = [self.git("status", "--porcelain"), self.git("rev-parse", "HEAD"), self.git("branch")]
        result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual(("pull_request", "https://github.com/example/project/pull/7", 3),
                         (result["status"], result.get("pull_request"), result["requests"]), result)
        self.assertEqual({"input": 300, "cached": 0, "output": 30}, result["usage"])
        self.assertEqual(before, [self.git("status", "--porcelain"), self.git("rev-parse", "HEAD"),
                                  self.git("branch")])
        self.assertEqual((self.root / "reader.py").read_text(), SOURCE)
        branch = result["branch"]
        self.assertEqual(sorted(["refs/heads/main", f"refs/heads/{branch}"]), self.branches())
        show = lambda path: self.git("--git-dir", str(self.remote), "show", f"{branch}:{path}").decode()
        self.assertEqual(SOURCE.replace(OLD, RIGHT), show("reader.py"))
        tests = show("test_rows.py")
        self.assertIn("    def test_open_end(self):\n        self.assertEqual(rows('A\\nB')", tests)
        self.assertTrue(tests.endswith('if __name__ == "__main__":\n    unittest.main()\n'))
        ledger = show("docs/found-issues.md")
        self.assertIn(ENTRY.replace("[open]", "[fixed]") + " (verified: ai) (fixed: 20", ledger)
        self.assertIn(OTHER + "\n", ledger)
        self.assertEqual("3", self.git("--git-dir", str(self.remote), "rev-list", "--count", branch).decode().strip())
        create = self.seen["gh"][-1]
        self.assertEqual(["pr", "create", "--repo", "github.com/example/project", "--base", "main", "--head", branch], create[:8])
        body = self.seen["body"][0]
        for part in ("test_open_end", "1 related case failed before and passes now", "1 new case covers",
                     "2 existing tests in 1 related file", "found none", "closes the report", "3 requests"):
            self.assertIn(part, body)
        again = self.fix()
        self.assertIn("already has a pull request", again["reason"])

    def test_each_model_works_in_its_own_isolated_thread(self):
        self.fix("--trial", tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        threads = self.seen["threads"]
        self.assertEqual(["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.3-astra"], [t["model"] for t in threads])
        for t in threads:
            self.assertEqual(([], [], True, "never"), (t["environments"], t["dynamicTools"], t["ephemeral"],
                                                       t["approvalPolicy"]))
        self.assertNotIn("test_one_row", self.seen["fix"][0])
        self.assertIn("test_open_end", self.seen["fix"][0])
        self.assertNotIn(str(self.root), json.dumps([self.seen["tests"], self.seen["fix"], self.seen["review"]]))

    def test_a_trial_leaves_a_patch_and_nothing_on_the_remote(self):
        result = self.fix("--trial", tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual(["refs/heads/main"], self.branches())
        self.assertEqual([], self.seen["gh"])
        patch = Path(result["patch_file"])
        self.assertEqual(0o600, patch.stat().st_mode & 0o777)
        self.git("apply", str(patch))
        self.assertEqual(b"", self.call(sys.executable, "-B", "test_rows.py").stdout)
        self.assertEqual(SOURCE.replace(OLD, RIGHT), (self.root / "reader.py").read_text())

    def test_failed_and_unusable_answers_are_corrected(self):
        broken = dict(cases=[case("test_open_end", "reported", "A\n", ["A"])], question="")
        result = self.fix("--trial", tests=[dict(cases=[]), broken, WRITTEN],
                          fix=["nonsense", dict(edits=[dict(old="absent", new="x")]), CARELESS, FIX], review=[ACCEPT])
        self.assertEqual(("checks_passed", 8), (result["status"], result["requests"]), result)
        self.assertIn("passes on the current code", self.seen["tests"][2])
        self.assertIn("exactly from a single excerpt", self.seen["fix"][2])
        self.assertIn("not ok", self.seen["fix"][3])

    def test_new_cases_hold_one_test_and_a_useless_one_is_dropped(self):
        both = dict(CASES[0], code=CASES[0]["code"] + "\n\ndef test_empty(self):\n    pass")
        wrong = case("test_wrong_belief", "keeps", "A\nB", ["A"])
        wrong["code"] = wrong["code"].replace("['A']", "['C']")
        broken = dict(case("test_broken_setup", "related", "A", ["A"]), code="def test_broken_setup(self):\n    absent")
        result = self.fix("--trial", tests=[dict(cases=[both], question=""), dict(cases=[CASES[0], wrong, broken], question="")],
                          fix=[FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("exactly one case", self.seen["tests"][1])
        self.assertEqual(1, result["test"]["cases"])

    def test_an_edit_that_stops_the_tests_is_corrected(self):
        loud = dict(edits=[dict(old=OLD, new="    print('x' * 600_000)\n" + RIGHT)])
        result = self.fix("--trial", tests=[WRITTEN], fix=[loud, loud, FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("did not finish", self.seen["fix"][1])
        self.assertIn("same change as before", self.seen["fix"][2])

    def test_other_test_files_that_import_the_source_are_compared(self):
        (self.root / "test_more.py").write_text(
            "import unittest\nfrom reader import rows\n\n\nclass More(unittest.TestCase):\n"
            "    def test_blank(self):\n        self.assertEqual(3, len(rows('A\\n\\nB\\n')))\n\n"
            "    @unittest.skip('later')\n    def test_later(self):\n        pass\n")
        self.git("add", ".")
        self.git("commit", "-qm", "more")
        self.git("push", "-q", "origin", "main")
        ends = dict(edits=[dict(old=OLD, new="    if '' in parts[:-1]:\n        __import__('os')._exit(0)\n" + RIGHT)])
        result = self.fix("--trial", tests=[WRITTEN], fix=[PARTIAL, ends, FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("More.test_blank", self.seen["fix"][1])
        self.assertIn("did not finish any more", self.seen["fix"][2])
        self.assertIn("3 existing tests in 2 related files", result["summary"])

    def commit(self, files):
        for name, text in files.items():
            (self.root / name).write_text(text)
        for command in (["add", "."], ["commit", "-qm", "change"], ["push", "-q", "origin", "main"]):
            self.git(*command)

    def test_the_edited_test_file_has_to_finish_as_a_whole(self):
        ends = "\n\nclass Ends(unittest.TestCase):\n    def test_ends(self):\n        __import__('os')._exit(0)\n"
        self.commit({"test_rows.py": TESTS.replace("\n\nif __name__", ends + "\n\nif __name__")})
        result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("needs_review", result["status"], result)
        self.assertIn("did not finish as a whole", result["reason"])
        self.assertEqual(["refs/heads/main"], self.branches())

    def test_a_related_file_that_stops_early_is_named(self):
        self.commit({"test_more.py": "import unittest\nfrom reader import rows\n\n\nclass More(unittest.TestCase):\n"
                                     "    def test_ends(self):\n        __import__('os')._exit(0)\n"})
        result = self.fix("--trial", tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertRegex(result["summary"], "Not compared, .*: `test_more.py`")

    def test_a_known_failure_that_is_solved_waits_for_a_person(self):
        known = ("    @unittest.expectedFailure\n    def test_no_break(self):\n"
                 "        self.assertEqual(rows('A\\nB'), ['A', 'B'])\n\n")
        self.commit({"test_rows.py": TESTS.replace("    def test_empty", known + "    def test_empty")})
        result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("needs_review", result["status"], result)
        self.assertIn("Rows.test_no_break is marked as a known failure", result["reason"])
        self.assertEqual(["refs/heads/main"], self.branches())

    def test_a_new_case_never_replaces_an_inherited_test(self):
        shared = ("class Shared:\n    def test_open_end(self):\n        self.assertTrue(True)\n\n"
                  "    def test_blank_row(self):\n        self.assertTrue(True)\n")
        self.commit({"shared.py": shared, "test_rows.py": TESTS.replace("import rows\n", "import rows\nfrom shared import Shared\n")
                     .replace("Rows(unittest", "Rows(Shared, unittest")})
        result = self.fix("--trial", tests=[WRITTEN], fix=[PARTIAL, FIX], review=[BLANK, ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        patch = Path(result["patch_file"]).read_text()
        for name in ("test_open_end_2", "test_blank_row_2"):
            self.assertIn(f"+    def {name}(self):", patch)
        self.assertIn("4 existing tests in 1 related file", result["summary"])

    def test_a_hang_or_a_flood_proves_an_objection_when_the_case_passed_before(self):
        loud = "    if '' in parts[:-1]:\n        print('x' * 600_000)\n"
        loud = dict(edits=[dict(old=OLD, new=loud + RIGHT)])
        result = self.fix(tests=[WRITTEN], fix=[loud, loud], review=[BLANK])
        self.assertEqual("needs_review", result["status"], result)
        self.assertIn("breaks something that worked", result["reason"])

    def test_an_existing_test_that_breaks_stops_a_change_the_new_tests_accept(self):
        only = dict(cases=[CASES[0]], question="")
        result = self.fix(tests=[only], fix=[CARELESS, dict(edits=[])], review=[])
        self.assertEqual("not_fixed", result["status"], result)
        self.assertIn("breaks an existing test", self.seen["fix"][1])
        self.assertIn('breaks the existing test "Rows.test_', result["reason"])
        self.assertEqual((["refs/heads/main"], []), (self.branches(), self.seen["review"]))

    def test_an_objection_counts_only_when_its_test_fails(self):
        result = self.fix("--trial", tests=[WRITTEN], fix=[FIX], review=[BLANK, BLANK])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("does not prove the objection", self.seen["review"][1])
        self.assertNotIn("test_blank_row", Path(result["patch_file"]).read_text())
        self.assertIn("could not prove with a test", result["summary"])
        self.assertIn(BLANK["why"], result["summary"])

    def test_a_crash_proves_an_objection_when_the_case_passed_before(self):
        crash = dict(BLANK, code="def test_blank_row(self):\n    first, blank, last = rows('A\\n\\nB\\n')")
        result = self.fix(tests=[WRITTEN], fix=[PARTIAL, PARTIAL], review=[crash])
        self.assertEqual("needs_review", result["status"], result)
        self.assertIn("breaks something that worked", result["reason"])

    def test_a_proven_objection_is_fixed_and_its_test_is_kept(self):
        result = self.fix("--trial", tests=[WRITTEN], fix=[PARTIAL, FIX], review=[BLANK, ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("test_blank_row", self.seen["fix"][1])
        patch = Path(result["patch_file"]).read_text()
        self.assertIn("+    def test_blank_row(self):", patch)
        self.assertIn("+" + RIGHT, patch)
        self.assertIn("found a problem in the first version", result["summary"])

    def test_a_change_that_is_proven_wrong_never_reaches_the_remote(self):
        for answers in (dict(fix=[PARTIAL, PARTIAL], review=[BLANK]), dict(fix=[PARTIAL, "tool"], review=[BLANK]),
                        dict(fix=[FIX], review=["tool"])):
            with self.subTest(answers=list(answers["review"])):
                result = self.fix(tests=[WRITTEN], **answers)
                self.assertEqual("needs_review", result["status"], result)
                self.assertEqual(["refs/heads/main"], self.branches())
                self.assertNotIn("test_blank_row", Path(result["patch_file"]).read_text())

    def test_an_open_question_goes_to_the_user_instead_of_a_guess(self):
        result = self.fix(tests=[dict(cases=[], question="Should a blank last row stay?")])
        self.assertEqual(("question", "Should a blank last row stay?", 1),
                         (result["status"], result["question"], result["requests"]))
        self.assertEqual(["refs/heads/main"], self.branches())

    def test_switching_off_or_moving_the_remote_stops_a_run_before_it_publishes(self):
        off = ["config", "--unset-all", "found-issues.v4autofix"]
        moved = ["remote", "set-url", "origin", "https://github.com/someone/else.git"]
        for change in (off, moved):
            for step in ("fix", "review"):
                with self.subTest(change=change[-1], step=step):
                    self.git("remote", "set-url", "origin", "https://github.com/example/project.git")
                    self.agree("--daily", "9")
                    answers = dict(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
                    answers[step] = [dict(git=change, answer=answers[step][0])]
                    result = self.fix(**answers)
                    self.assertEqual("blocked", result["status"], result)
                    self.assertIn("Stopped", result["reason"])
                    self.git("remote", "set-url", "origin", "https://github.com/example/project.git")
                    self.assertEqual(["refs/heads/main"], self.branches())

    def test_a_failed_publish_is_not_reported_as_a_success(self):
        self.env["GH_FAILS"] = "1"
        result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("blocked", result["status"], result)
        self.assertIn("could not be opened", result["reason"])
        self.assertIn(f"refs/heads/{result['branch']}", self.branches())
        self.git("push", "-q", "origin", f":refs/heads/{result['branch']}")
        hook = self.remote / "hooks/pre-receive"
        hook.write_text("#!/bin/sh\nexit 1\n")
        hook.chmod(0o755)
        result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("blocked", result["status"], result)
        self.assertIn("Could not push", result["reason"])
        self.assertTrue(Path(result["patch_file"]).exists())

    def test_private_tags_and_live_words_in_a_report_stay_harmless(self):
        entry = "- [open] 2026-12-21 reader.py:4 — rows() drops the last row, fixes #12 [skip ci] @octocat <img src=x>"
        self.write_ledger(f"# Found issues\n\n{entry}\n".encode())
        self.git("commit", "-qam", "report")
        self.git("push", "-q", "origin", "main")
        self.git("tag", "-am", "private", "v9.9.9")
        self.git("config", "push.followTags", "true")
        result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
        self.assertEqual("pull_request", result["status"], result)
        self.assertEqual(b"", self.git("ls-remote", "--tags", "origin"))
        create = self.seen["gh"][-1]
        message = self.git("--git-dir", str(self.remote), "log", "-1", "--format=%B", result["branch"]).decode()
        for text in (create[create.index("--title") + 1], message, self.seen["body"][0]):
            for live in ("#12", "[skip ci]", "@octocat"):
                self.assertNotIn(live, text)
        self.assertIn("```text\nrows() drops", self.seen["body"][0])

    def test_an_entry_that_is_settled_on_the_default_branch_is_left_alone(self):
        other = self.base / "other"
        self.git("clone", "-q", str(self.remote), str(other))
        ledger = other / "docs/found-issues.md"
        for change in (ENTRY.replace("[open]", "[fixed]") + " (fixed: 2026-12-22)", ENTRY + " (PR: example/project#5)"):
            ledger.write_text(f"# Found issues\n\n{change}\n{OTHER}\n")
            self.git("commit", "-qam", "update", cwd=other)
            self.git("push", "-q", "origin", "main", cwd=other)
            result = self.fix(tests=[WRITTEN], fix=[FIX], review=[ACCEPT])
            self.assertIn("is ahead of yours", result.get("reason", ""), result)
        ledger.write_text(f"# Found issues\n\n{OTHER}\n")
        done = ENTRY.replace("[open]", "[fixed]") + " (fixed: 2026-12-22)\n"
        ledger.with_name("found-issues-archive.md").write_text("# Archive\n\n" + done)
        self.git("add", ".", cwd=other)
        self.git("commit", "-qm", "archive", cwd=other)
        self.git("push", "-q", "origin", "main", cwd=other)
        self.assertIn("is ahead of yours", self.fix(tests=[WRITTEN]).get("reason", ""))
        self.assertEqual([], self.seen["tests"])
        # The same report came back after an earlier fix that this checkout knows.
        self.git("pull", "-q", "origin", "main")
        self.write_ledger(f"# Found issues\n\n{ENTRY}\n{OTHER}\n".encode())
        result = self.fix("--trial", tests=[dict(cases=[], question="Which?")])
        self.assertEqual("question", result["status"], result)

    def test_the_daily_limit_counts_runs_that_reached_a_model(self):
        self.agree("--daily", "1")
        self.env["PATH"] = self.env["PATH"].replace(str(self.tools), str(self.base / "absent"))
        self.assertIn("GitHub CLI", self.fix()["reason"]) if not shutil.which("gh") else None
        self.env["PATH"] = f"{self.tools}:{self.env['PATH']}"
        self.assertEqual(("blocked", 0), tuple(self.fix(number="99")[k] for k in ("status", "requests")))
        self.assertEqual("question", self.fix(tests=[dict(cases=[], question="Which?")])["status"])
        self.assertIn("limit of 1 a day", self.fix()["reason"])

    def test_a_killed_run_counts_toward_the_daily_limit(self):
        self.agree("--daily", "1")
        with self.assertRaises(AssertionError):
            self.fix("--trial", tests=["kill"])
        self.assertIn("limit of 1 a day", self.fix()["reason"])

    def test_a_stale_checkout_or_an_existing_branch_is_left_alone(self):
        (self.root / "reader.py").write_text("# newer\n" + SOURCE)
        self.git("commit", "-qam", "local work")
        self.write_ledger(f"# Found issues\n\n{ENTRY.replace(':4', ':5')}\n".encode())
        self.assertIn("differs on main", self.fix()["reason"])
        self.git("reset", "-q", "--hard", "HEAD~1")
        result = self.fix("--trial", tests=[dict(cases=[], question="Which?")])
        self.git("push", "-q", "origin", f"main:refs/heads/found-issues/reader-py-{result['issue_id'][:8]}")
        self.assertIn("already exists", self.fix()["reason"])

    def test_tests_cannot_reach_the_home_folder_the_network_or_the_checkout(self):
        secret = self.base / "secret.txt"
        secret.write_text("sign-in")
        code = f'''def test_open_end(self):
    import socket
    from pathlib import Path
    def tries(f):
        try:
            f()
            return True
        except OSError:
            return False
    self.assertFalse(tries(Path({str(secret)!r}).read_text), "read the home folder")
    self.assertFalse(tries(Path({str(self.root / 'reader.py')!r}).read_text), "read the checkout")
    tries(lambda: Path({str(self.root / 'new.txt')!r}).write_text("x"))  # Linux allows it in a throwaway layer.
    self.assertFalse(tries(lambda: socket.create_connection(("1.1.1.1", 53), 2)), "used the network")
    self.assertTrue(tries(lambda: Path("inside.txt").write_text("x")), "cannot write its own copy")
    self.assertEqual(rows("A\\nB"), ["A", "B"])'''
        written = dict(cases=[dict(name="test_open_end", kind="reported", place="Rows", code=code)], question="")
        result = self.fix("--trial", tests=[written], fix=[FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("Lists differ", result["summary"])
        self.assertFalse((self.root / "new.txt").exists())

    def test_a_test_cannot_read_the_environment_of_other_processes(self):
        self.env["FI_DUMMY_TOKEN"] = "from-the-shell"
        code = '''def test_open_end(self):
    import ctypes, os, sys
    found = b""
    for pid in (os.getppid(), os.getpid()):
        if sys.platform == "darwin":
            size, buffer = ctypes.c_size_t(1 << 20), ctypes.create_string_buffer(1 << 20)
            name = (ctypes.c_int * 3)(1, 49, pid)
            if ctypes.CDLL(None).sysctl(name, 3, buffer, ctypes.byref(size), None, 0) == 0:
                found += buffer.raw[:size.value]
        else:
            try:
                found += open(f"/proc/{pid}/environ", "rb").read()
            except OSError:
                pass
    self.assertNotIn(b"from-the-" + b"shell", found)
    self.assertEqual(rows("A\\nB"), ["A", "B"])'''
        written = dict(cases=[dict(name="test_open_end", kind="reported", place="Rows", code=code)], question="")
        result = self.fix("--trial", tests=[written], fix=[FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertIn("Lists differ", result["summary"])

    def running(self, mark):
        return subprocess.run(["pgrep", "-f", mark], capture_output=True, text=True).stdout.split()

    def test_no_process_outlives_the_run(self):
        mark = f"left-over-{os.getpid()}"
        code = f'''def test_open_end(self):
    import os, sys
    if os.fork() == 0:
        os.setsid()
        if os.fork() == 0:
            os.chdir("/")
            null = os.open(os.devnull, os.O_RDWR)
            for fd in (0, 1, 2):
                os.dup2(null, fd)
            os.execv(sys.executable, [sys.executable, "-c", "import time; time.sleep(60)", "{mark}"])
        os._exit(0)
    os.wait()
    self.assertEqual(rows("A\\\\nB"), ["A", "B"])'''.replace("\\\\", "\\")
        written = dict(cases=[dict(name="test_open_end", kind="reported", place="Rows", code=code)], question="")
        result = self.fix("--trial", tests=[written], fix=[FIX], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual([], self.running(mark))

    def test_a_killed_run_takes_its_tests_along(self):
        name = f"test_endless_{os.getpid()}"
        code = f"def {name}(self):\n    while True:\n        pass"
        self.seen.prepare(checkout=str(self.root), tests=[dict(cases=[dict(
            name=name, kind="reported", place="Rows", code=code)], question="")])
        run = subprocess.Popen([BIN, "autofix", "run", "3", "--trial"], cwd=self.root, env=self.env,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            self.wait_until(lambda: self.running(f"Rows.{name}"))
        finally:
            run.kill()
            run.wait()
        self.wait_until(lambda: not self.running(f"Rows.{name}"))

    def wait_until(self, done):
        until = time.monotonic() + 20
        while not done():
            self.assertLess(time.monotonic(), until)
            time.sleep(0.1)

    def test_claude_code_can_do_the_same_work(self):
        self.assertIn("Anthropic", self.agree("--with", "claude"))
        result = self.fix("--trial", tests=[WRITTEN], fix=["```json\n" + json.dumps(FIX) + "\n```"], review=[ACCEPT])
        self.assertEqual("checks_passed", result["status"], result)
        self.assertEqual([["tests", "opus"], ["fix", "sonnet"], ["review", "opus"]], self.seen["models"])

    @unittest.skipUnless(any(Path(p, "bats").is_file() for p in ("/opt/homebrew/bin", "/usr/local/bin", "/usr/bin")),
                         "no Bats here")
    def test_a_bats_project_works_the_same_way(self):
        (self.root / "rows.sh").write_text("#!/usr/bin/env bash\n# Print every row in brackets.\n"
                                           "while IFS= read -r row; do\n  printf '[%s]' \"$row\"\ndone\n")
        (self.root / "rows.sh").chmod(0o755)
        (self.root / "tests").mkdir()
        (self.root / "tests/rows.bats").write_text(
            "@test \"rows: two\" {\n  run bash -c \"printf 'A\\nB\\n' | ./rows.sh\"\n  [ \"$output\" = '[A][B]' ]\n}\n")
        self.write_ledger("# Found issues\n\n- [open] 2026-12-21 rows.sh:3 — rows.sh drops a last row "
                          "without a line break\n".encode())
        for command in (["add", "."], ["commit", "-qm", "rows"], ["push", "-q", "origin", "main"]):
            self.git(*command)
        body = "  run bash -c \"printf '{}' | ./rows.sh\"\n  [ \"$status\" -eq 0 ]\n  [ \"$output\" = '{}' ]"
        cases = [dict(name="rows: open $(end)", kind="reported", code=body.format("A\\nB", "[A][B]")),
                 dict(name="rows: two", kind="keeps", code=body.format("A\\n", "[A]"))]
        edit = dict(edits=[dict(old="read -r row; do", new='read -r row || [[ -n "$row" ]]; do')])
        result = self.fix(tests=[dict(cases=cases, question="")], fix=[edit],
                          review=[dict(verdict="accept", input="", why="", name="", code="")])
        self.assertEqual("pull_request", result["status"], result)
        text = self.git("--git-dir", str(self.remote), "show", f"{result['branch']}:tests/rows.bats").decode()
        self.assertIn('@test "rows: open (end)" {', text)
        self.assertIn('@test "rows: two (2)" {', text)
        mode = self.git("--git-dir", str(self.remote), "ls-tree", result["branch"], "rows.sh").decode()
        self.assertTrue(mode.startswith("100755"))


if __name__ == "__main__":
    unittest.main()
