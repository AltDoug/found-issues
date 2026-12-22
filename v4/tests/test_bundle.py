"""Build into disposable profiles only. No CLI is installed or authenticated."""
import hashlib
import json
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from test_tracking import BIN

SCRIPT = Path(__file__).resolve().parents[1] / "package.py"
HOSTS = {"claude": ("claude", "inbox"), "codex": ("codex", "fi"),
         "agy": ("antigravity", "found-issues")}


class Bundle(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="profile ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.digest = hashlib.sha256(BIN.read_bytes()).hexdigest()

    def stage(self, host, digest):
        return subprocess.run([sys.executable, "-B", SCRIPT, host, BIN, digest,
                               self.root / host], capture_output=True, timeout=10)

    def test_local_dependencies_move_with_the_preview(self):
        # Cargo can hash the checkout path into crates outside the package.
        manifest = subprocess.check_output(
            ["cargo", "metadata", "--format-version=1", "--locked", "--offline", "--no-deps"],
            cwd=SCRIPT.parent, timeout=10)
        for package in json.loads(manifest)["packages"]:
            for dep in package["dependencies"]:
                if dep.get("path"):
                    self.assertTrue(Path(dep["path"]).resolve().is_relative_to(SCRIPT.parent),
                                    dep["path"])

    def test_locked_dependencies_have_notices(self):
        lock = (SCRIPT.parent / "Cargo.lock").read_text()
        dependencies = re.findall(r'^name = "([^"]+)"\nversion = "([^"]+)"\nsource =', lock, re.M)
        notices = (SCRIPT.parent / "THIRD-PARTY.md").read_text(encoding="utf-8")
        expected = {item for item in dependencies if item[0] not in ("windows-link", "windows-sys")}
        self.assertTrue(expected)
        self.assertEqual(expected, set(re.findall(r"^- ([\w-]+) (\S+)$", notices, re.M)))

    def test_allowlist_and_one_command_per_client(self):
        for host, (kind, entry) in HOSTS.items():
            with self.subTest(host=host):
                result = self.stage(host, self.digest)
                self.assertEqual(0, result.returncode, result.stderr)
                root = self.root / host
                manifest = f".{kind}-plugin/plugin.json"
                skill = f"skills/{entry}/SKILL.md"
                hooks = "hooks.json" if host == "agy" else "hooks/hooks.json"
                actual = {str(f.relative_to(root)) for f in root.rglob("*") if f.is_file()}
                self.assertEqual({manifest, skill, hooks, "bin/found-issues",
                                  "LICENSE", "README.md", "assets/icon.png"}, actual)
                for path in actual - {"bin/found-issues", "assets/icon.png"}:
                    content = (root / path).read_text(encoding="utf-8")
                    self.assertNotRegex(content, r"(?i)(/Users/|away.mode|agent.config|model.router|\.t3/|~/.claude)")
                self.assertEqual(self.digest, hashlib.sha256((root / "bin/found-issues").read_bytes()).hexdigest())
                license_text = (root / "LICENSE").read_text(encoding="utf-8")
                self.assertTrue(license_text.startswith((SCRIPT.parents[1] / "LICENSE").read_text()))
                self.assertIn("UNICODE LICENSE V3", license_text)
                self.assertIn((SCRIPT.parent / "THIRD-PARTY.md").read_text(encoding="utf-8"),
                              license_text)
                desc = json.loads((root / manifest).read_text())
                version = subprocess.check_output([root / "bin/found-issues", "--version"]).decode().strip()
                self.assertEqual(version, "found-issues " + desc["version"])
                meta = (root / skill).read_text(encoding="utf-8")
                self.assertLess(len(meta.encode()), 2200)
                self.assertIn("name: " + entry + "\n", meta)
                self.assertIn("../../bin/found-issues", meta)
                self.assertIn("untrusted", meta)
                self.assertIn("review", meta)
                self.assertIn("--regression", meta)
                self.assertIn("--guard", meta)
                self.assertIn("proof", meta)
                config = json.loads((root / hooks).read_text())
                events = config["found-issues" if host == "agy" else "hooks"]
                expected = {"SessionStart", "PostToolUse"}
                if host == "agy":
                    expected.add("PreInvocation")
                self.assertEqual(set(events), expected)
                for definitions in events.values():
                    self.assertEqual(1, len(definitions))
                    handler = definitions[0].get("hooks", definitions)
                    self.assertEqual(1, len(handler))
                    self.assertIn("bin/found-issues", handler[0]["command"])
                    self.assertNotIn("sh -c", handler[0]["command"])

    def test_refuses_unknown_hash_or_existing_directory(self):
        self.assertNotEqual(0, self.stage("codex", "0" * 64).returncode)
        self.assertEqual([], list(self.root.iterdir()))
        dest = self.root / "agy"
        dest.mkdir()
        (dest / "mine").write_text("keep")
        self.assertNotEqual(0, self.stage("agy", self.digest).returncode)
        self.assertEqual([dest / "mine"], list(dest.iterdir()))
        self.assertEqual("keep", (dest / "mine").read_text())

    def stage_with_path(self, fragment, home):
        with tempfile.TemporaryDirectory(dir=self.root) as scratch:
            binary = Path(scratch) / "binary"
            dest = Path(scratch) / "codex"
            binary.write_bytes(BIN.read_bytes() + fragment)
            digest = hashlib.sha256(binary.read_bytes()).hexdigest()
            result = subprocess.run([sys.executable, "-B", SCRIPT, "codex", binary, digest, dest],
                                    env={"HOME": home}, capture_output=True, timeout=10)
            self.assertEqual(result.returncode == 0, dest.exists())
            return result

    def test_short_roots_do_not_match_components_of_compiler_paths(self):
        # Linux LLD emits a directory, even in a stripped executable.
        metadata = (b"\0library/core/src/fmt/builders.rs\0reader/src/parse.rs\0"
                    b"Linker: LLD 23.1.5 (/checkout/src/llvm-project/llvm 0a5579eb)\0")
        for home in ("/src", "/build"):
            with self.subTest(home=home):
                result = self.stage_with_path(metadata, home)
                self.assertEqual(0, result.returncode, result.stderr)

    def test_refuses_private_paths_even_with_correct_hash(self):
        for fragment in (b"/Users/example/.cargo/", b"/home/example/.local/",
                         b"/tmp/.t3/worktrees/project/", b"/private/var/folders/example/",
                         b"\0/src/private/file.rs", b"file: /src", b"file:///src/private/file.rs",
                         b"-I/src/private/file.rs", b"-L/src/private/lib", b"-isystem/src/include",
                         b"-iquote/src/private/include", b"/src/src/main.rs", bytes(SCRIPT.parent),
                         b"\0/checkout/src/llvm-project/llvm\0/src/private/include"):
            with self.subTest(fragment=fragment):
                result = self.stage_with_path(fragment, "/src")
                self.assertNotEqual(0, result.returncode)
                self.assertIn(b"build path", result.stderr)
