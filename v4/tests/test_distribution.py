"""Check the bytes a new user would receive without installing any host."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
import platform
import shutil
from unittest.mock import patch

from hosts import unpack
import distribute
from test_tracking import BIN

SCRIPT = Path(__file__).resolve().parents[1] / "distribute.py"


class Distribution(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="archives with spaces ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.digest = hashlib.sha256(BIN.read_bytes()).hexdigest()

    def build(self, name, binary=BIN, digest=None):
        return subprocess.run([sys.executable, "-B", SCRIPT, binary, digest or self.digest,
                               self.root / name], capture_output=True, timeout=20)

    def test_no_outputs_on_bad_inputs_or_existing_folder(self):
        destination = self.root / "existing"
        destination.mkdir()
        keep = destination / "keep"
        keep.write_text("mine")
        self.assertNotEqual(0, self.build("existing").returncode)
        self.assertEqual(["keep"], os.listdir(destination))
        self.assertEqual("mine", keep.read_text())
        self.assertNotEqual(0, self.build("bad", digest="0" * 64).returncode)
        bogus = self.root / "not the CLI"
        bogus.write_bytes(b"#!/bin/sh\nexit 1\n")
        self.assertNotEqual(0, self.build("bad", bogus, hashlib.sha256(bogus.read_bytes()).hexdigest()).returncode)
        self.assertFalse((self.root / "bad").exists())

    def test_catalog_registration_failure_cannot_install_an_old_catalog(self):
        shell = shutil.which("bash")
        self.assertIsNotNone(shell)
        for host in ("claude", "codex"):
            commands = distribute.guide(host).split("~~~sh\n")[2].split("~~~")[0]
            program = self.root / host
            program.write_text('#!/bin/sh\necho "$2"\nexit 1\n')
            program.chmod(0o700)
            run = subprocess.run([shell, "-c", commands], cwd=self.root, capture_output=True,
                                 env={"HOME": str(self.root), "PATH": str(self.root),
                                      "bundle": str(self.root)}, timeout=8)
            self.assertNotEqual(0, run.returncode)
            self.assertEqual(b"marketplace\n", run.stdout)

    @unittest.skipUnless((sys.platform, platform.machine()) in {("darwin", "arm64"), ("linux", "x86_64")},
                         "No preview archive target for this build host")
    def test_version_probe_runs_a_private_copy_of_verified_bytes(self):
        with patch.object(distribute.subprocess, "run") as run:
            def version(args, **kwargs):
                self.assertNotEqual(BIN.resolve(), Path(args[0]).resolve())
                self.assertEqual(BIN.read_bytes(), Path(args[0]).read_bytes())
                return subprocess.CompletedProcess(args, 0, b"found-issues 4.0.0-alpha.3\n", b"")
            run.side_effect = version
            distribute.target(BIN, self.digest)
            run.assert_called_once()

    @unittest.skipUnless((sys.platform, platform.machine()) in {("darwin", "arm64"), ("linux", "x86_64")},
                         "No preview archive target for this build host")
    def test_three_repeatable_archives_with_one_entry_and_an_offline_cli(self):
        for name in ("first", "again"):
            result = self.build(name)
            self.assertEqual(0, result.returncode, result.stderr)
        directory = self.root / "first"
        self.assertEqual(4, len(os.listdir(directory)))
        sums = (directory / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(3, len(sums))
        seen = set()
        for line in sums:
            digest, name = line.split("  ")
            archive = directory / name
            self.assertEqual(digest, hashlib.sha256(archive.read_bytes()).hexdigest())
            self.assertEqual(archive.read_bytes(), (self.root / "again" / name).read_bytes())
            target = "darwin-arm64" if sys.platform == "darwin" else "linux-x86_64"
            self.assertRegex(name, rf"^found-issues-4\.0\.0-alpha\.3-(claude|codex|agy)-{target}\.tar\.gz$")
            host = name.split("-")[-3]
            seen.add(host)
            base = name[:-7]
            plugin = "found-issues" if host == "agy" else "plugins/found-issues"
            with tarfile.open(archive, "r:gz") as tar:
                entries = tar.getmembers()
                self.assertEqual(8 if host == "agy" else 9, len(entries))
                self.assertEqual(len(entries), len({f.name for f in entries}))
                for member in entries:
                    self.assertTrue(member.isfile())
                    self.assertTrue(member.name.startswith(base + "/"), member.name)
                    self.assertNotIn("..", Path(member.name).parts)
                    self.assertEqual((0, 0, 0), (member.uid, member.gid, member.mtime))
                    self.assertEqual(0o755 if member.name.endswith("/bin/found-issues") else 0o644,
                                     member.mode)
                self.assertEqual(1, sum(f.name.endswith("/SKILL.md") for f in entries))
                self.assertIn(b"doctor", tar.extractfile(base + "/INSTALL.md").read())
            altered = self.root / "altered.tar.gz"
            altered.write_bytes(archive.read_bytes() + b"extra")
            with self.assertRaisesRegex(ValueError, "differs"):
                unpack(self.root, host, altered)
            self.assertFalse((self.root / base).exists())
            with patch.dict(os.environ, {"TAR_OPTIONS": "--strip-components=1"}):
                root = unpack(self.root, host, archive)
            cli = root / plugin / "bin/found-issues"
            self.assertEqual(self.digest, hashlib.sha256(cli.read_bytes()).hexdigest())
            if host != "agy":
                catalog, = root.rglob("marketplace.json")
                self.assertEqual("found-issues-local", json.loads(catalog.read_bytes())["name"])
            output = subprocess.check_output([cli, "list", "--json"], cwd=root, timeout=10,
                                             env={"HOME": str(root), "PATH": "/none"})
            self.assertEqual([], json.loads(output))
            guide = (root / "INSTALL.md").read_text(encoding="utf-8")
            demo = guide.split("~~~sh\n")[1].split("~~~")[0]
            run = subprocess.run(["bash", "-eu"], input=demo.encode("utf-8"), cwd=root,
                                 env={"HOME": str(self.root), "TMPDIR": str(self.root),
                                      "PATH": os.environ["PATH"], "GIT_CONFIG_NOSYSTEM": "1"},
                                 check=True, capture_output=True, timeout=20)
            self.assertIn(b"Recorded. No fix scheduled.", run.stdout)
            self.assertIn(b"1 open", run.stdout)
            printed, = [line.removeprefix("Demo folder: ") for line in run.stdout.decode().splitlines()
                        if line.startswith("Demo folder: ")]
            folder = Path(printed)
            self.assertTrue(folder.resolve().is_relative_to(self.root.resolve()))
            # Start a new process with no PATH or prior shell state.
            restored = subprocess.check_output([cli, "list", "--path", "reader.py"], cwd=folder,
                                              env={"HOME": str(self.root), "PATH": "/none"}, timeout=5)
            self.assertIn(b"expected two rows without a final LF, got one", restored)
            self.assertIn('cd "$demo"', guide.split("## Add one plugin")[1])
            if host != "agy":
                self.assertIn(f"{host} plugin marketplace remove found-issues-local", guide)
        self.assertEqual({"claude", "codex", "agy"}, seen)
