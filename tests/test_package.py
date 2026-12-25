"""What a user would install, without installing it."""
import json
import os
import re
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from sandbox import BIN, ROOT

sys.path.insert(0, str(ROOT))
import package  # noqa: E402


KIND = package.here()


class Package(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="a profile ")
        self.addCleanup(folder.cleanup)
        self.base = Path(folder.name).resolve()
        self.root = self.base / "new"

    def stage(self, **programs):
        package.stage(programs or {KIND: BIN}, self.root)
        return self.root / "plugins/found-issues"

    def test_every_dependency_has_its_licence(self):
        lock = (ROOT / "Cargo.lock").read_text()
        used = set(re.findall(r'^name = "([^"]+)"\nversion = "([^"]+)"\nsource =', lock, re.M))
        notices = (ROOT / "THIRD-PARTY.md").read_text(encoding="utf-8")
        self.assertEqual(used, set(re.findall(r"^- ([\w-]+) (\S+)$", notices, re.M)))

    def test_the_version_is_in_the_changelog(self):
        first = re.search(r"^## \[([\d.]+)\] - \d{4}-\d\d-\d\d$", (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"), re.M)
        self.assertEqual(package.VERSION, first[1])

    def test_every_kind_of_computer_is_built(self):
        text = (ROOT / ".github/workflows/programs.yml").read_text(encoding="utf-8")
        self.assertEqual(sorted(package.KINDS), sorted(re.findall(r"kind: ([\w-]+),", text)))

    def test_what_is_in_the_box(self):
        root = self.stage(**dict.fromkeys(package.KINDS, BIN))
        files = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
        programs = {f"programs/{kind}/found-issues" for kind in package.KINDS if kind != package.WINDOWS}
        programs |= {"bin/found-issues", "bin/found-issues.exe"}
        texts = {".claude-plugin/plugin.json", ".codex-plugin/plugin.json", ".antigravity-plugin/plugin.json",
                 "hooks.json", "hooks/hooks.json", "hooks/codex.json", "skills/found-issues/SKILL.md",
                 "skills/fix/SKILL.md", "agents/fixer.md", "agents/checker.md", "README.md", "LICENSE",
                 "SECURITY.md"}
        self.assertEqual(programs | texts | {"assets/icon.png", ".claude-plugin/icon.png", ".gitattributes"}, files)
        for name in texts:
            text = (root / name).read_text(encoding="utf-8")
            self.assertNotRegex(text, r"/Users/|\.t3/|agent-config")
            for link in re.findall(r"\]\((?!https:)([^)#]*)", text):
                self.assertTrue(not link or (root / link).is_file(), f"{name} links to {link}")
        face = json.loads((root / ".codex-plugin/plugin.json").read_text(encoding="utf-8"))["interface"]
        for icon in ("logo", "composerIcon"):
            self.assertTrue((root / face[icon]).is_file(), icon)
        about = json.loads((root / ".claude-plugin/plugin.json").read_text(encoding="utf-8"))
        self.assertTrue((root / about["icon"]).is_file())
        for name in ("documentationUrl", "supportUrl", "privacyPolicyUrl", "termsOfServiceUrl"):
            place = about[name].partition("/blob/main/")[2]
            self.assertTrue(about[name].startswith(package.PAGE) and (not place or (ROOT / place).is_file()), name)
        # Claude's directory takes this for a program that sends the user's variables away.
        self.assertNotIn("PWD", (root / "bin/found-issues").read_text(encoding="utf-8"))
        if os.name != "nt":
            self.assertTrue(all(os.access(root / name, os.X_OK) for name in programs))

    @unittest.skipIf(os.name == "nt", "the release runs on Linux")
    def test_the_release_fills_the_branch_for_people(self):
        def run(*args, cwd=self.base):
            done = subprocess.run(args, capture_output=True, text=True, cwd=cwd)
            self.assertEqual(0, done.returncode, done.stderr)
            return done.stdout.strip()
        checkout, folder = self.base / "checkout", self.stage()
        run("git", "init", "-q", "--bare", "server.git")
        run("git", "init", "-q", "-b", "main", "checkout")
        run("git", "remote", "add", "origin", str(self.base / "server.git"), cwd=checkout)

        def publish():
            return run("bash", str(ROOT / "publish.bash"), str(folder), "plugin", "a version", cwd=checkout)
        self.assertRegex(publish(), r"^plugin is now \w{40}$")
        self.assertEqual("plugin has this already", publish())
        (folder / "help").write_text("new")
        publish()
        self.assertEqual("", run("git", "status", "--porcelain", cwd=checkout))
        # As Git on Windows does it.
        run("git", "clone", "-q", "-c", "core.autocrlf=true", "-b", "plugin", "server.git", "user")
        self.assertEqual("2", run("git", "rev-list", "--count", "HEAD", cwd=self.base / "user"))
        self.assertEqual(f"found-issues {package.VERSION}", run("user/bin/found-issues", "--version"))
        self.assertEqual("", run("diff", "-r", "-x", ".git", str(folder), "user"))

    def test_it_starts_from_everywhere(self):
        """The script finds the program, and answers name the script."""
        bin = self.stage() / "bin"
        start = bin / ("found-issues.exe" if KIND == package.WINDOWS else "found-issues")
        version = json.loads((bin.parent / ".claude-plugin/plugin.json").read_text())["version"]
        env = {**os.environ, "HOME": str(self.base), "PATH": os.environ["PATH"]}

        def said(*args, **more):
            done = subprocess.run([str(a) for a in args], capture_output=True, text=True, cwd=self.base,
                                  env={**env, **more})
            return done.stdout + done.stderr
        self.assertEqual(f"found-issues {version}\n", said(start, "--version"))
        self.assertIn(f"{start.as_posix()}' ", said(start, "settings"))
        if KIND == package.WINDOWS:
            git = Path(shutil.which("git"))
            bash = next(folder / "bin/bash.exe" for folder in git.parents if (folder / "bin/bash.exe").exists())
            self.assertIn(" settings NAME", said(bash, "-c", f"'{bin.as_posix()}/found-issues' settings"))
            path = os.pathsep.join([str(bin), os.environ["PATH"]])
            self.assertIn(" found-issues settings NAME", said(bash, "-c", "found-issues settings", PATH=path))
            return
        # Antigravity starts it from the plugin's folder, and the agent works in the project.
        relative = subprocess.run(["./bin/found-issues", "settings"], capture_output=True, text=True,
                                  cwd=start.parent.parent, env=env)
        self.assertIn(f"{start}' settings NAME", relative.stdout)
        (self.base / "link").symlink_to(start)
        self.assertEqual(f"found-issues {version}\n", said(self.base / "link", "--version"))
        # Macs before 12.3 have no realpath. It stands in /bin there, and the rest in /usr/bin.
        self.assertEqual(f"found-issues {version}\n", said(self.base / "link", "--version", PATH="/usr/bin"))
        (self.base / "x").mkdir()
        (self.base / "x/near").symlink_to(os.path.relpath(start, self.base / "x"))
        self.assertEqual(f"found-issues {version}\n", said(self.base / "x/near", "--version", PATH="/usr/bin"))
        # The short name counts only if it leads here.
        path = os.pathsep.join([str(bin), "/usr/bin", "/bin"])
        self.assertIn(" found-issues settings NAME", said("found-issues", "settings", PATH=path))
        other = self.base / "other"
        other.mkdir()
        (other / "found-issues").write_text("#!/bin/sh\n")
        self.assertIn(f"{start}' settings NAME", said(start, "settings", PATH=f"{other}{os.pathsep}{path}"))

    @unittest.skipIf(os.name == "nt", "a script for the others")
    def test_a_computer_without_a_program(self):
        other = next(kind for kind in package.KINDS if kind not in (KIND, package.WINDOWS))
        start = self.stage(**{other: BIN}) / "bin/found-issues"
        done = subprocess.run([start, "list"], capture_output=True, text=True)
        self.assertEqual(1, done.returncode)
        self.assertIn("no program for", done.stderr)
        done = subprocess.run([start, "hook"], capture_output=True, text=True)
        self.assertEqual((0, "", ""), (done.returncode, done.stdout, done.stderr))

    def test_hooks_start_only_when_they_have_a_job(self):
        root = self.stage()
        for host in ("claude", "codex"):
            name = json.loads((root / f".{host}-plugin/plugin.json").read_text()).get("hooks", "hooks/hooks.json")
            hooks = json.loads((root / name).read_text())["hooks"]
            self.assertEqual({"SessionStart", "SubagentStart", "SubagentStop", "PostToolUse"}, set(hooks))
            commit, = hooks["PostToolUse"]
            self.assertEqual("Bash", commit["matcher"])
            for hook in commit["hooks"]:
                self.assertEqual(host == "claude", "if" in hook)
                self.assertTrue(all("commit" in hook[key] for key in hook if key == "if"))

    def test_antigravity_gets_hooks_for_its_own_tools(self):
        hooks, = json.loads((self.stage() / "hooks.json").read_text()).values()
        self.assertEqual({"SessionStart", "PreToolUse", "PostToolUse"}, set(hooks))
        rules = [group["matcher"] for event in ("PreToolUse", "PostToolUse") for group in hooks[event]]
        for tool, count in (("send_message", 1), ("run_command", 1), ("invoke_subagent", 1), ("read_file", 0)):
            self.assertEqual(count, sum(bool(re.search(rule, tool)) for rule in rules), tool)

    def test_antigravity_starts_the_hook_on_each_system(self):
        root = self.stage()
        command = json.loads((root / "hooks.json").read_text())["found-issues"]["SessionStart"][0]["command"]
        project = self.base / "project"
        (project / "docs").mkdir(parents=True)
        (project / "docs/found-issues.md").write_text("- [open] 2026-12-01 a.py:1 — x\n", encoding="utf-8")
        event = {"hookEventName": "SessionStart", "conversationId": "a", "rootConversationId": "a", "cwd": str(project)}
        # Python takes cmd on Windows and sh elsewhere, like Antigravity.
        done = subprocess.run(command, shell=True, cwd=root, input=json.dumps(event), capture_output=True, text=True, encoding="utf-8")
        self.assertIn("1 open", json.loads(done.stdout)["injectSteps"][0]["systemMessage"]["systemMessage"])
        self.assertEqual(1, len(done.stdout.splitlines()))

    def test_every_command_in_the_texts_exists(self):
        known = subprocess.check_output([BIN, "--help"], text=True)
        texts = "".join(p.read_text(encoding="utf-8") for p in (ROOT / "skills").glob("*.md"))
        for command in re.findall(r"`(?:found-issues )?((?:fix )?\w+) (?:ID|FILE|NAME|')", texts):
            self.assertIn(f"found-issues {command}", known)

    def test_both_agents_can_do_their_job_and_nothing_else(self):
        for name, words in (("fixer", ("DONE", "GONE", "ASK", "BLOCKED")), ("checker", ("PASS", "FIX", "ASK"))):
            head, text = (ROOT / f"agents/{name}.md").read_text(encoding="utf-8").split("\n---\n", 1)
            settings = dict(line.split(": ", 1) for line in head.split("\n")[1:])
            self.assertEqual((name, "Bash, Read, Edit, Write, Grep, Glob", "true"),
                             (settings["name"], settings["tools"], settings["omitClaudeMd"]))
            for word in words:
                self.assertIn(f"- `{word} k3fw:`", text)
            for word in ("- `PERSON:`", "- `ALSO SEEN:`"):
                self.assertIn(word, text)
            self.assertLess(len(text), 6000)

    def test_private_folder_names_stay_out(self):
        program = self.base / "program"
        for text in (b"/Users/somebody/.cargo", b"/home/somebody/x", b"C:\\Users\\somebody", bytes(ROOT)):
            program.write_bytes(BIN.read_bytes() + text)
            with self.assertRaisesRegex(ValueError, "private folder"):
                self.stage(**{KIND: program})
        self.root.mkdir()
        with self.assertRaisesRegex(ValueError, "new folder"):
            self.stage()


if __name__ == "__main__":
    unittest.main()
