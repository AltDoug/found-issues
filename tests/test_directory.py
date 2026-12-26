"""The edition for OpenAI's plugin directory, against the rules that the directory has written down."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

from sandbox import BIN, ROOT

sys.path.insert(0, str(ROOT))
import directory  # noqa: E402
import package  # noqa: E402

KIND = package.here()


class Directory(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="a profile ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "new"

    def stage(self, **programs):
        directory.stage(programs or {KIND: BIN}, self.root)
        return self.root

    def test_what_is_in_the_box(self):
        root = self.stage(**dict.fromkeys(package.KINDS, BIN))
        files = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
        skill = "skills/found-issues"
        programs = {f"{skill}/programs/{kind}/found-issues" for kind in package.KINDS if kind != package.WINDOWS}
        programs |= {f"{skill}/bin/found-issues", f"{skill}/bin/found-issues.exe"}
        texts = {".codex-plugin/plugin.json", "README.md", "LICENSE", "SECURITY.md", "skills/setup/SKILL.md",
                 *(f"{skill}/{name}" for name in ("SKILL.md", "fix.md", "help.md", "agents/fixer.md", "agents/checker.md"))}
        self.assertEqual(programs | texts | {"assets/icon.png"}, files)
        for name in texts:
            text = (root / name).read_text(encoding="utf-8")
            self.assertNotRegex(text, r"/Users/|\.t3/|agent-config|COMMAND|LINES")
            if name.startswith("skills/"):
                # Nothing that only the other edition has. A skill can reach only its own folder.
                self.assertNotRegex(text, r"found-issues:(fixer|checker)|start of the session wrote|\.\./|status line|version 3|Antigravity|Gemini")
            for link in re.findall(r"\]\((?!https:|#)([^)#]*)", text):
                self.assertTrue((root / name).parent.joinpath(link).is_file(), f"{name} links to {link}")
        if os.name != "nt":
            self.assertTrue(all(os.access(root / name, os.X_OK) for name in programs))

    def test_the_rules_for_a_listing(self):
        """https://developers.openai.com/plugins/deploy/submission#listing-metadata"""
        root = self.stage()
        about = json.loads((root / ".codex-plugin/plugin.json").read_text(encoding="utf-8"))
        self.assertNotIn("hooks", about)
        self.assertFalse([p for p in root.rglob("*") if "hooks" in p.name])
        self.assertIs(True, about["requires_local_executor"])
        self.assertTrue((root / about["extensions"]["com.openai"]["onboardingSkill"]).is_file())
        face = about["interface"]
        for name, most in (("displayName", 30), ("shortDescription", 30), ("longDescription", 4000), ("developerName", 80)):
            self.assertTrue(0 < len(face[name]) <= most, name)
        self.assertLessEqual(len(about["keywords"]), 25)
        self.assertLessEqual(len(face["defaultPrompt"]), 3)
        self.assertTrue(all(len(prompt) <= 128 and "@" not in prompt for prompt in face["defaultPrompt"]))
        for name in ("logo", "composerIcon"):
            self.assertTrue((root / face[name]).is_file())
        for name in ("websiteURL", "supportURL", "privacyPolicyURL", "termsOfServiceURL"):
            self.assertTrue(face[name].startswith("https://"))
            if "/blob/main/" in face[name]:
                self.assertTrue((ROOT / face[name].split("/blob/main/")[1]).is_file(), name)

    def test_the_skills(self):
        root = self.stage()
        for name in ("found-issues", "setup"):
            text = (root / f"skills/{name}/SKILL.md").read_text(encoding="utf-8")
            head = dict(line.split(": ", 1) for line in text.split("\n---\n")[0].split("\n")[1:])
            self.assertEqual(name, head["name"])
            self.assertLessEqual(len(head["description"]), 1024)
            # The directory forbids a trigger that is broader than the purpose.
            self.assertNotRegex(head["description"], r"(?i)\b(always|every task|must)\b")
        known = subprocess.check_output([BIN, "--help"], text=True)
        for part in ("SKILL.md", "fix.md"):
            text = (root / "skills/found-issues" / part).read_text(encoding="utf-8")
            for command in re.findall(r"`(?:found-issues )?((?:fix )?\w+) (?:ID|FILE|NAME|')", text):
                self.assertIn(f"found-issues {command}", known)

    def test_the_program_finds_the_guides(self):
        """The program looks for them next to its own folder, here inside the skill."""
        skill = self.stage() / "skills/found-issues"
        start = skill / ("bin/found-issues.exe" if KIND == package.WINDOWS else "bin/found-issues")
        project = self.root.parent / "project"
        project.mkdir()
        env = {**os.environ, "HOME": str(project.parent), "XDG_CONFIG_HOME": str(project.parent / "config"),
               "APPDATA": str(project.parent / "config")}
        # An app can hide from the program which one it is. This edition is only for Codex.
        for name in [name for name in env if name.startswith(("CLAUDE", "CODEX"))]:
            del env[name]

        def run(*args):
            done = subprocess.run([str(arg) for arg in args], cwd=project, env=env, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(0, done.returncode, done.stderr)
            return done.stdout
        (project / "a.py").write_text("print(1)\n")
        run("git", "init", "-q", "-b", "main")
        run("git", "config", "user.name", "x")
        run("git", "config", "user.email", "x@example.org")
        run(start, "log", "a.py:1 — prints 1, and should print 2")
        run("git", "add", "-A")
        run("git", "commit", "-qm", "start")
        ident, = [row["id"] for row in json.loads(run(start, "list", "--json"))]
        self.assertIn(f"{(skill / 'agents/fixer.md').as_posix()}", run(start, "fix", "start", ident))


if __name__ == "__main__":
    unittest.main()
