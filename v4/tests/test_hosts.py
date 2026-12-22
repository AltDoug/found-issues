"""Test the local checks without invoking a user's plugin managers."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import hosts
from examples import ISSUE
from test_tracking import BIN


class LocalChecks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="local checks ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()

    def test_clean_start_and_recovery_even_after_removal(self):
        p = hosts.Profile(self.root, "claude")

        def cli(*args, **options):
            return p.run(BIN, *args, cwd=p.repo, **options)

        self.assertFalse(p.ledger.exists())
        self.assertIn(b"No open issues", cli())
        self.assertFalse(p.ledger.exists())
        p.record(cli)
        p.unchanged()
        p.recover(BIN)
        p.ledger.write_text(p.ledger.read_text().replace("receives two", "changed"))
        with self.assertRaises(AssertionError):
            p.recover(BIN)
        with self.assertRaises(AssertionError):
            p.unchanged()

    def test_old_history_cannot_disappear_during_recording(self):
        p = hosts.Profile(self.root, "claude")
        p.ledger.parent.mkdir()
        p.ledger.write_text("# Existing history\n\n")

        def lossy(*args, **options):
            if args == ("log", ISSUE):
                p.ledger.unlink()
            return p.run(BIN, *args, cwd=p.repo, **options)

        with self.assertRaises(AssertionError):
            p.record(lossy)

    def test_recovery_requires_the_post_rollback_write_and_detects_extra_rows(self):
        p = hosts.Profile(self.root, "claude", upgrading=True)

        def record(text):
            p.run(BIN, "log", text, cwd=p.repo)

        record(hosts.OLD_ISSUE)
        record(ISSUE)
        p.recover(BIN)
        with self.assertRaises(AssertionError):
            p.recover(BIN, rolled_back=True)
        record(hosts.ROLLBACK_ISSUE)
        p.recover(BIN, rolled_back=True)
        with p.ledger.open("a") as out:
            out.write("- [deferred] 2026-12-21 reader.py:2 — unintended extra record\n")
        with self.assertRaises(AssertionError):
            p.recover(BIN, rolled_back=True)

    def test_every_host_gets_two_separate_profiles_with_the_right_archive(self):
        legacy = self.root / "old"
        (legacy / ".claude-plugin").mkdir(parents=True)
        (legacy / ".claude-plugin/plugin.json").write_text(json.dumps({"version": "3.16.1"}))
        args = ["hosts.py", "all", "--archive", str(self.root), "--legacy", str(legacy)]
        with patch("sys.argv", args), patch("shutil.which", return_value="host"), \
             patch.object(hosts, "target", return_value="linux-x86_64"), \
             patch("builtins.print") as output, patch.object(hosts, "Profile") as profile:
            hosts.main()
            self.assertIn("6 local installation checks passed", output.call_args.args[0])
            calls = [call.args for call in profile.call_args_list]
            self.assertEqual([False, True] * 3,
                             [call.kwargs["upgrading"] for call in profile.call_args_list])
            self.assertEqual(6, len({folder for folder, _, _ in calls}))
            self.assertEqual(["claude", "claude", "codex", "codex", "agy", "agy"],
                             [host for _, host, _ in calls])
            for _, host, archive in calls:
                self.assertEqual(self.root, archive.parent)
                self.assertEqual(f"found-issues-{hosts.VERSION}-{host}-linux-x86_64.tar.gz", archive.name)
            self.assertEqual([None, legacy] * 3,
                             [c.args[0] for c in profile.return_value.cycle.call_args_list])
            output.reset_mock()
            profile.return_value.cycle.side_effect = RuntimeError("rollback failed")
            with self.assertRaisesRegex(RuntimeError, "rollback failed"):
                hosts.main()
            self.assertNotIn("checks passed", str(output.call_args_list))

    def test_partial_checks_cannot_pass_as_all_hosts(self):
        for flags in ([], ["--archive", str(self.root)], ["--legacy", str(self.root)]):
            with patch("sys.argv", ["hosts.py", "all", *flags]), patch("sys.stderr"), \
                 patch.object(hosts, "Profile") as profile, self.assertRaises(SystemExit) as err:
                hosts.main()
            self.assertEqual(2, err.exception.code)
            profile.assert_not_called()
