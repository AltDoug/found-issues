"""Exercise the private preview path without touching a real profile."""
import hashlib
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from test_tracking import BIN

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import distribute
import preview


class Candidate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.home = self.root / "home"
        self.home.mkdir()
        self.dest = self.home / ".local/bin/fi4"
        self.digest = hashlib.sha256(BIN.read_bytes()).hexdigest()

    def test_local_command_leaves_existing_commands_and_profile_alone(self):
        self.dest.parent.mkdir(parents=True)
        previous = self.dest.with_name("found-issues")
        previous.write_text("keep me")
        env = dict(HOME=str(self.home), PATH=os.environ["PATH"])
        cmd = [sys.executable, "-B", preview.__file__, "install", str(BIN), self.digest]
        subprocess.run(cmd, cwd=self.root, env=env, check=True, capture_output=True, timeout=15)
        self.assertTrue(self.dest.is_file())
        self.assertFalse(self.dest.is_symlink())
        self.assertEqual(0o700, self.dest.stat().st_mode & 0o777)
        self.assertEqual(BIN.read_bytes(), self.dest.read_bytes())
        self.assertEqual(b"found-issues 4.0.0-alpha.3\n",
                         subprocess.check_output([self.dest, "--version"], env=env, timeout=5))
        self.assertEqual("keep me", previous.read_text())
        self.assertEqual([".local"], os.listdir(self.home))
        result = subprocess.run(cmd, cwd=self.root, env=env, capture_output=True, timeout=15)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(BIN.read_bytes(), self.dest.read_bytes())

    def test_refuses_wrong_input_untrusted_directory_and_occupied_name(self):
        with self.assertRaises(ValueError):
            preview.install(BIN, "0" * 64, self.home)
        self.assertFalse(self.dest.parent.exists())
        self.dest.parent.mkdir(parents=True)
        self.dest.parent.chmod(0o777)
        with self.assertRaises(ValueError):
            preview.install(BIN, self.digest, self.home)
        self.dest.parent.chmod(0o700)
        other = self.home / "private"
        self.dest.symlink_to(other)
        with self.assertRaises((OSError, ValueError)):
            preview.install(BIN, self.digest, self.home)
        self.assertFalse(other.exists())
        self.dest.unlink()
        self.dest.parent.rmdir()
        self.dest.parent.symlink_to(self.root)
        with self.assertRaises(ValueError):
            preview.install(BIN, self.digest, self.home)
        self.assertFalse((self.root / "fi4").exists())

    def test_all_six_assets_are_reproduced_offline_without_executing_foreign_code(self):
        # Cross-target fixtures are data. They must never be executed.
        executables = {}
        assets = self.root / "all"
        assets.mkdir()
        manifest = []
        for arch, header in (("darwin-arm64", bytes.fromhex("cffaedfe0c000001")),
                             ("linux-x86_64", b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0")):
            binary = self.root / arch
            binary.write_bytes(header + b"fixture")
            digest = hashlib.sha256(binary.read_bytes()).hexdigest()
            executables[arch] = (binary, digest)
            for host in distribute.HOSTS:
                file = distribute.bundle(host, binary, digest, arch, self.root, assets)
                manifest.append(f"{hashlib.sha256(file.read_bytes()).hexdigest()}  {file.name}\n")
        sums = assets / "SHA256SUMS"
        sums.write_text("".join(sorted(manifest)))
        with patch("subprocess.run", side_effect=AssertionError("executed foreign binary")):
            self.assertEqual(6, preview.verify(assets, executables))
            sums.write_text("".join(sorted(manifest + [manifest[0]])))
            with self.assertRaises(ValueError):
                preview.verify(assets, executables)
            sums.write_text("".join(sorted(manifest)))
            bad = assets / "unrelated"
            bad.write_text("other")
            with self.assertRaises(ValueError):
                preview.verify(assets, executables)
            bad.unlink()
            file.write_bytes(file.read_bytes() + b"trailing content")
            with self.assertRaises(ValueError):
                preview.verify(assets, executables)
            file.unlink()
            with self.assertRaises(ValueError):
                preview.verify(assets, executables)

    @unittest.skipUnless(sys.platform == "darwin" and platform.machine() == "arm64", "Apple signing")
    def test_adhoc_passes_locally_and_cannot_pass_the_distribution_check(self):
        preview.signature(BIN)
        with self.assertRaisesRegex(ValueError, "Developer ID"):
            preview.signature(BIN, "AAAAAAAAAA")
