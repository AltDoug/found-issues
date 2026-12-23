"""Coming from version 3: the counter, old commands, old parts and the first session."""
import json
import os
import re

from test_fix import Fixing

OLD = "env FOUND_ISSUES_HARNESS=codex "


class Upgrade(Fixing):
    def setUp(self):
        super().setUp()
        self.home = self.base / "home"

    def write(self, path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def entries(self, *lines):
        self.write(self.list, "# Found issues\n\n" + "".join(f"- {line}\n" for line in lines))
        self.commit("list")

    # ---- the counter

    def test_the_counter_of_version_3_keeps_working(self):
        self.assertEqual("", self.fi("status", "--format=segment"))
        self.entries("[open] 2026-12-01 src/a.py:1 — one", "[deferred] 2026-12-01 src/a.py:2 — two",
                     "[fixed] 2026-12-01 src/a.py:3 — three (verified: ai) (fixed: 2026-12-02)")
        self.assertEqual(" | \x1b[31m1 issue\x1b[0m", self.fi("status", "--format=segment", "--cwd", self.root,
                                                              cwd=self.base))
        self.assertEqual("1 issue", self.fi("status", "--format", "plain", f"--cwd={self.root}", cwd=self.base))
        self.entries("[open] [!] 2026-12-01 src/a.py:1 — one", "[open] 2026-12-01 src/a.py:2 — two (PR: o/r#7)",
                     "[open] 2026-12-01 src/a.py:3 — three (decide: a or b?)", "[open] 2026-12-01 src/a.py:4 — four")
        self.assertEqual("1 critical · 2 other · 1 in PR · ❓1", self.fi("status", "--format=plain"))
        self.assertEqual(" | \x1b[1;31m1 critical\x1b[0m · \x1b[31m2 other\x1b[0m · \x1b[33m1 in PR\x1b[0m"
                         " · \x1b[36m❓1\x1b[0m", self.fi("status"))
        self.entries()
        self.assertEqual("0 open", self.fi("status", "--format=plain"))
        self.assertEqual("", self.fi("status"))
        self.fi("settings", "list", "off")
        self.assertEqual("", self.fi("status", "--format=plain"))
        # Nothing to complain about in a line that is drawn all the time.
        self.assertEqual("", self.fi("status", "--cwd", self.base / "nowhere", cwd=self.base))
        self.refused("status", "--format=xml")

    def test_an_old_command_says_what_to_do_now(self):
        for command, text in (("annotate-pr", "close ID"), ("sync", "close ID"), ("decide", "answer ID"),
                              ("autofix", "settings auto-fix on"), ("install-statusline", "status"),
                              ("doctor-statusline", "upgrade"), ("install-codex-hooks", "upgrade")):
            said = self.refused(command, "12", "--pick", "x")
            self.assertIn(f"`{command}` belongs to version 3", said)
            self.assertIn(text, said)
        self.assertIn("unknown command", self.refused("nonsense"))

    # ---- entries that are already solved

    def test_an_entry_with_a_pull_request_is_not_fixed_again(self):
        self.entries("[open] 2026-12-01 src/a.py:3 — prints nothing (PR: o/r#7)")
        said = self.fi()
        ident = re.search(r"(\w{4})  \[in o/r#7\]", said)[1]
        self.assertIn("[in o/r#7] src/a.py:3 — prints nothing", said)
        self.assertNotIn("fix start", said)
        self.github(**{"pr view": "OPEN"})
        self.assertIn("o/r#7 already solves", self.refused("fix", "start", ident))
        self.answer(pr_view="CLOSED")
        self.assertIn("Reserved", self.fi("fix", "start", ident))

    def test_what_is_merged_gets_closed(self):
        self.entries("[open] 2026-12-01 src/a.py:1 — merged (PR: o/r#7)")
        there = self.git("rev-parse", "HEAD").strip()
        self.git("switch", "-qc", "side")
        self.commit("not merged")
        side = self.git("rev-parse", "HEAD").strip()
        self.git("switch", "-q", "main")
        self.entries("[open] [!] 2026-12-01 src/a.py:1 — merged (PR: o/r#7)",
                     f"[open] 2026-12-01 src/a.py:2 — committed (commit: {there[:9]})",
                     f"[open] 2026-12-01 src/a.py:3 — elsewhere (commit: {side[:9]})",
                     "[open] 2026-12-01 src/a.py:4 — a guess (PR-auto: o/r#7)", "[open] 2026-12-01 src/a.py:5 — new")
        self.github(**{"pr view": "OPEN"})
        self.assertRegex(self.fi("upgrade"), r"still open in the list: \w{4}\.\n")
        self.answer(pr_view="MERGED")
        self.assertRegex(self.fi("upgrade"), r"still open in the list: \w{4}, \w{4}\.\nAfter a yes .* upgrade --yes")
        self.assertEqual(5, len(self.rows("open")))
        self.assertRegex(self.fi("upgrade", "--yes"), r"^Closed \w{4}, \w{4}\. Commit docs/found-issues.md")
        self.assertEqual(["elsewhere", "a guess", "new"], [row["symptom"] for row in self.rows("open")])
        self.assertIn("(PR: o/r#7) (verified: review) (fixed: ", self.list.read_text(encoding="utf-8"))
        self.assertEqual("Version 3 left nothing behind here.", self.fi("upgrade"))

    # ---- old parts on this computer

    def codex(self, version):
        home = self.home / ".codex"
        for number in ("3.16.2", version):
            (home / f"plugins/cache/altdoug-plugins/found-issues/{number}").mkdir(parents=True, exist_ok=True)
        for name in ("session-start", "stop-reminder"):
            self.write(home / f"found-issues/hooks/{name}.sh", "old")
        old = {"type": "command", "command": f"{OLD}'{home}/found-issues/hooks/session-start.sh'"}
        mine = {"type": "command", "command": "/mine.sh"}
        hooks = {"SessionStart": [{"hooks": [mine, old]}], "Stop": [{"hooks": [old]}]}
        return self.write(home / "hooks.json", json.dumps({"hooks": hooks})), {"hooks": {"SessionStart": [{"hooks": [mine]}]}}

    def test_old_codex_hooks_go_after_a_yes(self):
        file, expected = self.codex("4.0.0")
        before = file.read_text()
        said = self.fi("upgrade")
        self.assertIn("2 hooks of version 3 are still in ~/.codex/hooks.json", said)
        self.assertEqual(before, file.read_text())
        self.assertIn("Removed 2 old hooks", self.fi("upgrade", "--yes"))
        self.assertEqual(expected, json.loads(file.read_text()))
        self.assertEqual(before, (file.parent / "hooks.json.before-found-issues-4").read_text())
        self.assertFalse((file.parent / "found-issues").exists())
        self.assertEqual("Version 3 left nothing behind here.", self.fi("upgrade"))

    def test_codex_with_version_3_keeps_its_hooks(self):
        file, _ = self.codex("3.17.0")
        before = file.read_text()
        said = self.fi("upgrade", "--yes")
        self.assertIn("Codex still has version 3", said)
        self.assertNotIn("After a yes", said)
        self.assertEqual(before, file.read_text())
        self.assertTrue((file.parent / "found-issues/hooks/stop-reminder.sh").exists())

    def test_the_short_command_and_the_old_notes(self):
        short = self.write(self.home / ".claude/commands/fi.md", "---\n---\n\nRun /found-issues:$ARGUMENTS\n")
        self.write(self.home / ".claude/found-issues/autofix/a__b/queue/1.json", "{}")
        said = self.fi("upgrade")
        self.assertIn("/fi still calls commands of version 3", said)
        self.assertIn("in ~/.claude/found-issues. They", said)
        self.assertIn("1 automatic fixes were still waiting", said)
        self.assertIn("/fi works with version 4 now", self.fi("upgrade", "--yes"))
        self.assertIn("found-issues:fix to solve something, for this: $ARGUMENTS", short.read_text())
        self.assertTrue((self.home / ".claude/found-issues/autofix").exists())
        # A command that the user wrote stays.
        short.write_text("My own /fi")
        self.fi("upgrade", "--yes")
        self.assertEqual("My own /fi", short.read_text())

    def test_the_old_format_check_no_longer_stops_a_commit(self):
        hook = self.write(self.root / ".git/hooks/pre-commit", "#!/usr/bin/env bash\n"
                          "# pre-commit.sh — git pre-commit hook (per-repo, opt-in)\n#\nexit 1\n")
        hook.chmod(0o755)
        self.assertRegex(self.fi("upgrade"), r"hooks/pre-commit is the format check of version 3")
        self.assertIn("no longer runs", self.fi("upgrade", "--yes"))
        self.commit("goes through")
        self.assertTrue(hook.with_name("pre-commit.version-3").exists())
        self.write(hook, "#!/bin/sh\n# the user's own\nexit 0\n")
        self.assertEqual("Version 3 left nothing behind here.", self.fi("upgrade", "--yes"))
        self.assertTrue(hook.exists())

    def test_the_first_session_says_once_what_is_new(self):
        new = "Version 4 of Found Issues has replaced version 3"
        self.assertNotIn(new, self.hook("SessionStart"))
        (self.home / ".claude/found-issues").mkdir(parents=True)
        self.env["CI"] = "1"
        self.assertNotIn(new, self.hook("SessionStart"))
        del self.env["CI"]
        self.assertNotIn(new, self.hook("SubagentStart", agent_type="Explore") or "")
        self.assertIn(new, self.hook("SessionStart"))
        self.assertNotIn(new, self.hook("SessionStart"))
        self.assertTrue(any("version-4" in files for _, _, files in os.walk(self.home)))
