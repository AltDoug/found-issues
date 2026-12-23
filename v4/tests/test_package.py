"""What a user would install, without installing it."""
import json
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from sandbox import BIN, ROOT

sys.path.insert(0, str(ROOT))
import package  # noqa: E402


class Package(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="a profile ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def stage(self, host):
        package.stage(host, BIN, self.root / host)
        return self.root / host / ("found-issues" if host == "agy" else "plugins/found-issues")

    def test_every_dependency_has_its_licence(self):
        lock = (ROOT / "Cargo.lock").read_text()
        used = set(re.findall(r'^name = "([^"]+)"\nversion = "([^"]+)"\nsource =', lock, re.M))
        notices = (ROOT / "THIRD-PARTY.md").read_text(encoding="utf-8")
        self.assertEqual(used, set(re.findall(r"^- ([\w-]+) (\S+)$", notices, re.M)))

    def test_what_is_in_the_box(self):
        for host, kind in package.HOSTS.items():
            with self.subTest(host=host):
                root = self.stage(host)
                files = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
                hooks = "hooks.json" if host == "agy" else "hooks/hooks.json"
                self.assertEqual({f".{kind}-plugin/plugin.json", hooks, "skills/found-issues/SKILL.md",
                                  "bin/found-issues", "README.md", "LICENSE", "assets/icon.png"}, files)
                manifest = json.loads((root / f".{kind}-plugin/plugin.json").read_text())
                said = subprocess.check_output([root / "bin/found-issues", "--version"], text=True)
                self.assertEqual(f"found-issues {manifest['version']}\n", said)
                for name in files - {"bin/found-issues", "assets/icon.png"}:
                    text = (root / name).read_text(encoding="utf-8")
                    self.assertNotRegex(text, r"/Users/|\.t3/|agent-config")

    def test_hooks_start_only_when_they_have_a_job(self):
        for host in ("claude", "codex"):
            hooks = json.loads((self.stage(host) / "hooks/hooks.json").read_text())["hooks"]
            self.assertEqual({"SessionStart", "SubagentStart", "PostToolUse"}, set(hooks))
            commit, = hooks["PostToolUse"]
            self.assertEqual("Bash", commit["matcher"])
            for hook in commit["hooks"]:
                self.assertEqual(host == "claude", "if" in hook)
                self.assertTrue(all("commit" in hook[key] for key in hook if key == "if"))

    def test_every_command_in_the_texts_exists(self):
        known = subprocess.check_output([BIN, "--help"], text=True)
        texts = (ROOT / "skill.md").read_text(encoding="utf-8")
        for command in re.findall(r"`(?:found-issues )?(\w+) (?:ID|FILE|list|')", texts):
            self.assertIn(f"found-issues {command}", known)

    def test_private_folder_names_stay_out(self):
        program = self.root / "program"
        for text in (b"/Users/somebody/.cargo", b"/home/somebody/x", bytes(ROOT)):
            program.write_bytes(BIN.read_bytes() + text)
            with self.assertRaisesRegex(ValueError, "private folder"):
                package.stage("claude", program, self.root / "new")
        (self.root / "claude").mkdir()
        with self.assertRaisesRegex(ValueError, "new folder"):
            package.stage("claude", BIN, self.root / "claude")


if __name__ == "__main__":
    unittest.main()
