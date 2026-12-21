"""No repairs, trust changes or job dispatch are allowed during diagnosis."""
import json

from test_tracking import Checkout


class Doctor(Checkout):
    def setUp(self):
        super().setUp()
        self.home = self.base / "alternate codex's home"
        self.home.mkdir()
        self.env["CODEX_HOME"] = str(self.home)
        self.hooks = self.home / "hooks.json"

    def test_earlier_settings_are_information_only(self):
        self.assertIn("Tracking only", self.cli("doctor"))
        self.assertIn("No 3.x opt-in", self.cli("doctor"))
        self.git("config", "--global", "found-issues.autofix", "true")
        config = self.base / ".gitconfig"
        before = config.read_bytes()
        result = self.cli("doctor")
        self.assertIn("paused", result)
        self.assertIn("rollback", result)
        self.assertEqual(before, config.read_bytes())
        self.git("config", "found-issues.autofix", "off")
        self.assertIn("No 3.x opt-in", self.cli("doctor"))
        self.git("config", "found-issues.autofix", "invalid")
        self.assertIn("unknown", self.cli("doctor"))
        self.assertFalse(self.ledger.exists())
        self.assertFalse((self.base / ".cache").exists())

    def test_no_git_respects_read_only_and_offline_work(self):
        self.env["PATH"] = "/nonexistent"
        self.assertIn("unavailable", self.cli("doctor"))
        self.assertFalse(self.ledger.exists())
        self.assertIn("Tracking only", self.cli())

    def test_legacy_codex_user_hooks_are_reported_without_executing_or_printing_them(self):
        cmd = str(self.home / "found-issues/hooks/session-start.sh").replace("'", "'\\''")
        marker = "env FOUND_ISSUES_HARNESS=codex "
        hooks = [{"type": "command", "command": "echo NEVERPRINT"},
                 {"type": "command", "command": marker + "'" + cmd + "'"}]
        self.hooks.write_text(json.dumps({"hooks": {"SessionStart": [{"hooks": hooks}]}}))
        before = self.hooks.read_bytes()
        self.assertNotIn("Codex", self.cli("doctor"))
        result = self.cli("doctor", "--codex")
        self.assertIn("3.x user hooks", result)
        self.assertIn("separate profile", result)
        self.assertNotIn("NEVERPRINT", result)
        self.assertNotIn(str(self.home), result)
        self.assertEqual(before, self.hooks.read_bytes())
        self.assertFalse((self.home / "found-issues").exists())

    def test_missing_or_corrupt_wiring_cannot_certify_hook_trust(self):
        self.assertIn("/hooks", self.cli("doctor", "--codex"))
        self.assertFalse(self.hooks.exists())
        for data in ("{", "[]", '{"hooks":null}', '{"hooks":{"SessionStart":42}}'):
            self.hooks.write_text(data)
            self.assertIn("unknown", self.cli("doctor", "--codex"))
            self.assertEqual(data, self.hooks.read_text())
        self.hooks.unlink()
        self.hooks.symlink_to(self.root / "reader.py")
        self.assertIn("unknown", self.cli("doctor", "--codex"))
        self.reject("doctor", "--trust")

    def test_other_users_commands_cannot_be_mistaken_for_our_shims(self):
        other = {"type": "command", "command": "echo 'env FOUND_ISSUES_HARNESS=codex'"}
        self.hooks.write_text(json.dumps({"hooks": {"Stop": [{"hooks": [other]}]}}))
        result = self.cli("doctor", "--codex")
        self.assertNotIn("3.x user hooks", result)
        self.assertIn("/hooks", result)
