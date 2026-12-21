"""Exercise a private PATH in a disposable linked worktree. Never install globally."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from benchmark import digest
from fixtures import environment, mixed, simple, validate

ROOT = Path(__file__).resolve().parents[2]
BASH = ROOT / "evals/reader/optimized.bash"


class Package(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="reader install ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.home = self.root / "profile"
        self.bin = self.home / "cli/bin"
        self.bin.mkdir(parents=True)
        self.cli = self.bin / "found-issues"
        self.tools = self.root / "unix"
        self.tools.mkdir()
        for name in ("awk", "bash", "dirname", "tr"):
            (self.tools / name).symlink_to(shutil.which(name))
        (self.home / "lib").mkdir()
        shutil.copyfile(ROOT / "lib/parse-entries.sh", self.home / "lib/parse-entries.sh")

        parent = self.root / "project"
        parent.mkdir()
        self.repo = parent / ".claude/worktrees/linked checkout"
        for args in (["init", "-q"], ["-c", "user.name=Test", "-c", "user.email=test@example.org",
                     "commit", "-q", "--allow-empty", "-m", "test"],
                     ["worktree", "add", "-q", "--detach", self.repo, "HEAD"]):
            subprocess.run(["git", *args], cwd=parent, env=environment(self.home),
                           capture_output=True, check=True, timeout=10)
        self.assertTrue((self.repo / ".git").is_file())
        (parent / ".found-issues.md").write_bytes(simple(1)[0])
        self.ledger = self.repo / "docs/found-issues.md"
        self.ledger.parent.mkdir()
        self.data, self.rows = mixed()
        self.ledger.write_bytes(self.data)
        self.env = environment(self.home)
        self.env["PATH"] = os.pathsep.join(map(str, (self.bin, self.tools)))

    def probe(self, path="found-issues"):
        result = subprocess.run([path, "list", "--json", "--status=all"], cwd=self.repo,
                                env=self.env, capture_output=True, timeout=10, check=True)
        self.assertEqual(result.stderr, b"")
        validate(result.stdout, self.rows)
        self.assertEqual(self.ledger.read_bytes(), self.data)

    def stage(self, source, approved):
        # Test local artifacts only. A real distributor must authenticate the
        # expected digest independently of the bytes being installed.
        with tempfile.NamedTemporaryFile(dir=self.bin, delete=False) as tmp:
            staged = Path(tmp.name)
        try:
            shutil.copyfile(source, staged)
            if digest(staged) != approved:
                raise ValueError("unexpected artifact")
            staged.chmod(0o700)
            self.probe(staged)
            staged.replace(self.cli)
        finally:
            staged.unlink(missing_ok=True)

    def test_bad_update_preserves_previous_install(self):
        self.stage(BASH, digest(BASH))
        self.probe()
        broken = self.root / "corrupt"
        broken.write_bytes(b"invalid executable")
        wrong = self.root / "always empty"
        wrong.write_text("#!/bin/sh\nprintf '[]\\n'\n")
        for src, approved in [(self.root / "missing", digest(BASH)), (wrong, digest(BASH)),
                              (broken, digest(broken)), (wrong, digest(wrong))]:
            with self.subTest(src=src):
                with self.assertRaises((OSError, ValueError)):
                    self.stage(src, approved)
                self.assertEqual(list(self.bin.iterdir()), [self.cli])
                self.assertEqual(digest(self.cli), digest(BASH))
                self.probe()

    def test_fixture_refuses_wrong_digest_or_existing_directory(self):
        from host_fixture import build
        with self.assertRaises(ValueError):
            build(self.root / "bad", "codex", BASH, "0" * 64)
        self.assertFalse((self.root / "bad").exists())
        with self.assertRaises(FileExistsError):
            build(self.repo, "claude", BASH, digest(BASH))
        self.assertEqual(self.ledger.read_bytes(), self.data)

    @unittest.skipUnless(os.environ.get("FI_PACKAGE"), "set FI_PACKAGE to a release build")
    def test_thin_host_fixtures(self):
        from host_fixture import build
        rust = Path(os.environ["FI_PACKAGE"]).resolve(strict=True)
        approved = os.environ["FI_PACKAGE_SHA256"]
        for host, entry, directory in (("claude", "inbox", ".claude-plugin"),
                                       ("codex", "fi", ".codex-plugin"),
                                       ("agy", "found-issues", ".antigravity-plugin")):
            with self.subTest(host=host):
                pkg = self.root / host
                build(pkg, host, rust, approved)
                files = {str(x.relative_to(pkg)) for x in pkg.rglob("*") if x.is_file()}
                self.assertEqual(files, {"bin/found-issues", "assets/icon.png", "README.md",
                                         "LICENSE", f"{directory}/plugin.json",
                                         f"skills/{entry}/SKILL.md"})
                manifest = json.loads((pkg / directory / "plugin.json").read_text())
                self.assertEqual(manifest["name"], "found-issues")
                self.assertNotIn("hooks", manifest)
                skill = pkg / "skills" / entry / "SKILL.md"
                self.assertIn(f"\nname: {entry}\n", skill.read_text())
                self.assertIn("../../bin/found-issues", skill.read_text())
                self.assertIn("list --summary", skill.read_text())
                self.assertNotIn("list --json", skill.read_text())
                executable = skill.parent / "../../bin/found-issues"
                self.assertEqual(digest(executable), approved)
                self.env["PATH"] = str(pkg / "bin")
                self.probe()

    @unittest.skipUnless(os.environ.get("FI_PACKAGE"), "set FI_PACKAGE to a release build")
    def test_standalone_upgrade_rollback_and_removal(self):
        rust = Path(os.environ["FI_PACKAGE"]).resolve(strict=True)
        approved = os.environ["FI_PACKAGE_SHA256"]
        self.stage(BASH, digest(BASH))
        self.probe()
        tools = self.env["PATH"]
        self.env["PATH"] = str(self.bin)  # No shell, compiler, Git or fallback.
        self.stage(rust, approved)
        self.assertEqual(shutil.which("found-issues", path=self.env["PATH"]), str(self.cli))
        self.assertEqual(digest(self.cli), approved)
        self.probe()
        self.env["PATH"] = tools
        self.stage(BASH, digest(BASH))
        self.assertEqual(digest(self.cli), digest(BASH))
        self.probe()
        self.cli.unlink()
        self.assertIsNone(shutil.which("found-issues", path=tools))
        self.assertEqual(self.ledger.read_bytes(), self.data)
