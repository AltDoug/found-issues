"""Exercise one-shot approvals without launching a model or a container."""
import hashlib
import json
import os
from pathlib import Path
import sys
from contextlib import nullcontext
from unittest.mock import Mock, patch

from examples import ISSUE, REGRESSION
from test_tracking import BIN, Checkout

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pilot import job, models, sandbox


class Pilot(Checkout):
    def setUp(self):
        super().setUp()
        self.cli("log", ISSUE)
        (self.root / "test_rows.py").write_text(REGRESSION)
        self.commit()
        self.previous = Path.cwd()
        os.chdir(self.root)
        self.addCleanup(os.chdir, self.previous)
        env = patch.dict(os.environ, self.env, clear=True)
        env.start()
        self.addCleanup(env.stop)
        self.linux = self.base / "linux"
        self.linux.write_bytes(b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\x00")
        self.args = ["next", "--native", str(BIN), "--linux", str(self.linux),
                     "--image", "example@sha256:" + "a" * 64, "--model", "chosen-model",
                     "--provider", "codex", "--case", "test_rows.Rows.test_keep_unterminated_row",
                     "--expect", "reader lost last record", "--test", "test_rows.py"]
        self.providers = self.swap(models, "identify", return_value={"path": "/opt/cli", "id": "owned"})
        self.sandbox = self.swap(sandbox, "identify", return_value={"id": "approved-image"})
        self.check = self.swap(sandbox, "check", return_value={"status": "blocked"})
        self.ask = Mock()
        self.swap(models, "conversation", side_effect=lambda spec: nullcontext(self.ask))
        self.probe = dict(status="reproduced", before={"total": 4, "failed": 1, "cases_id": "a" * 40})
        self.edit = dict(old="return parts[:-1]", new="return parts[:-1] if not parts[-1] else parts")

    def commit(self):
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "fixture")

    def swap(self, module, name, **kwargs):
        override = patch.object(module, name, **kwargs)
        self.addCleanup(override.stop)
        return override.start()

    def plan(self):
        plan = job.process(self.args)
        self.assertEqual("plan", plan["status"])
        self.assertFalse(plan["publish"] or plan["merge"])
        self.assertEqual(1, plan["max_calls"])
        self.assertIn("reader.py", plan["prompt"])
        self.assertIn("test_keep_unterminated_row", plan["prompt"])
        self.check.assert_not_called()
        self.ask.assert_not_called()
        return plan

    def execute(self, plan):
        return job.process([*self.args, "--approve-one-call", plan["approval"]])

    def test_only_exact_consent_can_run_and_red_baseline_costs_nothing(self):
        plan = self.plan()
        for flag, value in (("--model", "another"), ("--case", "different"), ("--expect", "different")):
            with self.subTest(flag=flag):
                index = self.args.index(flag) + 1
                old, self.args[index] = self.args[index], value
                with self.assertRaises(ValueError):
                    self.execute(plan)
                self.args[index] = old
        self.check.assert_not_called()
        result = self.execute(plan)
        self.assertEqual(("blocked", 0), (result["status"], result["calls"]))
        self.ask.assert_not_called()

    def test_approval_expires_before_execution(self):
        plan = self.plan()
        with patch.object(job.time, "time", return_value=plan["expires"]):
            with self.assertRaisesRegex(ValueError, "expired"):
                self.execute(plan)
        self.check.assert_not_called()
        self.ask.assert_not_called()

    def test_a_local_opt_out_overrides_a_global_enable(self):
        self.git("config", "--global", "found-issues.autofix", "true")
        with self.assertRaises(ValueError):
            job.process(self.args)
        self.git("config", "found-issues.autofix", "false")
        self.plan()

    def test_rejected_output_keeps_usage_and_cannot_be_retried_by_an_unrelated_commit(self):
        plan = self.plan()
        self.check.return_value = self.probe
        self.ask.side_effect = models.Rejected([32, 3, 7])
        result = self.execute(plan)
        self.assertEqual(("unverified", [32, 3, 7]), (result["status"], result["usage"]))
        (self.root / "notes.md").write_text("other work")
        self.commit()
        with self.assertRaisesRegex(ValueError, "reserved"):
            job.process(self.args)
        self.ask.assert_called_once()

    def test_source_export_ignores_distribution_attributes_and_excludes_history(self):
        import base64
        (self.root / ".gitattributes").write_text("reader.py export-ignore\n")
        self.commit()
        plan = self.plan()
        pack = base64.b64decode(job.snapshot(plan["tree"]))
        checkout = self.base / "copy"
        checkout.mkdir()
        self.git("init", "-q", "--object-format=sha1", cwd=checkout)
        self.git("index-pack", "--strict", "--stdin", stdin=pack, cwd=checkout)
        self.git("read-tree", plan["tree"], cwd=checkout)
        self.git("checkout-index", "--all", cwd=checkout)
        self.assertEqual((self.root / "reader.py").read_bytes(), (checkout / "reader.py").read_bytes())
        types = self.git("cat-file", "--batch-all-objects", "--batch-check=%(objecttype)", cwd=checkout)
        self.assertEqual({b"tree", b"blob"}, set(types.splitlines()))

    def test_no_permission_from_legacy_project_settings_or_dirty_sources(self):
        self.git("config", "found-issues.autofix", "true")
        with self.assertRaises(ValueError):
            job.process(self.args)
        self.git("config", "found-issues.autofix", "false")
        plan = self.plan()
        (self.root / "test_rows.py").write_text("pass")
        with self.assertRaises(ValueError):
            self.execute(plan)
        self.ask.assert_not_called()

    def test_scope_change_and_stop_between_baseline_and_model(self):
        plan = self.plan()
        self.git("remote", "add", "origin", "https://example.invalid/project.git")
        with self.assertRaises(ValueError):
            self.execute(plan)
        self.git("remote", "remove", "origin")

        def stopped(*_args):
            Path(plan["stop_file"]).touch()
            return self.probe

        self.check.side_effect = stopped
        with self.assertRaisesRegex(ValueError, "stopped"):
            self.execute(plan)
        self.check.assert_called_once()
        self.ask.assert_not_called()

    def test_no_retry_after_failed_model_or_incomplete_result(self):
        plan = self.plan()
        self.check.return_value = self.probe
        self.ask.side_effect = ValueError("no usage")
        with self.assertRaises(ValueError):
            self.execute(plan)
        record = json.loads(Path(plan["receipt"]).read_text())
        self.assertEqual(1, record["calls"])
        self.assertIsNone(record["usage"])
        self.assertEqual("interrupted", record["status"])
        with self.assertRaises(ValueError):
            self.execute(plan)
        self.ask.assert_called_once()

    def test_verified_edit_remains_local_and_uncommitted(self):
        plan = self.plan()
        start = self.git("rev-parse", "HEAD")
        ledger = self.ledger.read_bytes()
        self.ask.return_value = (json.dumps(self.edit), [20, 5, 10])
        verified = dict(status="checks_passed", before=self.probe["before"],
                        after=dict(self.probe["before"], failed=0), verified=True, attempts=1)
        self.check.side_effect = [self.probe, verified]
        result = self.execute(plan)
        self.assertEqual("review", result["status"])
        self.assertEqual([20, 5, 10], result["usage"])
        self.assertEqual(1, result["calls"])
        self.assertEqual(2, self.check.call_count)
        patchfile = Path(result["patch"])
        self.git("apply", "--check", patchfile)
        self.assertEqual(hashlib.sha256(patchfile.read_bytes()).hexdigest(), result["sha256"])
        self.assertFalse(patchfile.is_relative_to(self.root))
        self.assertEqual(ledger, self.ledger.read_bytes())
        self.assertEqual(start, self.git("rev-parse", "HEAD"))
        self.assertEqual(b"", self.git("status", "--porcelain"))
        with self.assertRaises(ValueError):
            self.execute(plan)

    def test_missing_case_identity_cannot_spend_a_call(self):
        plan = self.plan()
        self.check.return_value = dict(status="reproduced", before=dict(total=4, failed=1))
        result = self.execute(plan)
        self.assertEqual(("blocked", 0), (result["status"], result["calls"]))
        self.ask.assert_not_called()

    def test_equal_counts_with_different_controls_withhold_the_patch(self):
        plan = self.plan()
        self.ask.return_value = (json.dumps(self.edit), [21, 2, 3])
        changed = dict(self.probe["before"], cases_id="b" * 40)
        self.check.side_effect = [self.probe, dict(status="checks_passed", verified=True,
                                  attempts=1, before=changed, after=dict(changed, failed=0))]
        result = self.execute(plan)
        self.assertEqual("unverified", result["status"])
        self.assertNotIn("patch", result)
        self.assertFalse((Path(plan["scratch"]) / "review.patch").exists())

    def test_missing_proof_cannot_create_a_patch(self):
        plan = self.plan()
        self.ask.return_value = (json.dumps(self.edit), [11, 2, 3])
        self.check.side_effect = [self.probe, {"status": "checks_passed", "verified": True}]
        result = self.execute(plan)
        self.assertEqual("unverified", result["status"])
        self.assertNotIn("patch", result)

    def test_guard_is_bound_to_consent_and_kept_out_of_the_prompt(self):
        guard = "test_hidden.py"
        (self.root / guard).write_text("# secret independent case\n")
        self.commit()
        self.args.extend(["--guard", guard])
        plan = self.plan()
        self.assertNotIn("secret independent case", plan["prompt"])
        self.assertNotIn(guard, plan["prompt"])
        self.args.pop()
        self.args.pop()
        with self.assertRaisesRegex(ValueError, "approval mismatch"):
            self.execute(plan)
        self.args.extend(["--guard", guard])
        self.ask.return_value = (json.dumps(self.edit), [11, 2, 3])
        self.check.side_effect = [self.probe, dict(status="checks_passed", verified=True, attempts=1,
                                  before=self.probe["before"], after=dict(self.probe["before"], failed=0))]
        result = self.execute(plan)
        self.assertEqual("unverified", result["status"])
        self.assertNotIn("patch", result)

    def test_wrong_account_or_stop_after_baseline_costs_nothing(self):
        plan = self.plan()
        self.check.return_value = self.probe
        self.providers.side_effect = [plan["host"], {"path": "/opt/cli", "id": "other"}]
        with self.assertRaisesRegex(ValueError, "account"):
            self.execute(plan)
        self.ask.assert_not_called()
        receipt = json.loads(Path(plan["receipt"]).read_text())
        self.assertEqual(("interrupted", 0), (receipt["status"], receipt["calls"]))

    def test_untracked_guard_fails_before_model_use(self):
        (self.root / "temp.py").write_text("pass")
        with self.assertRaisesRegex(ValueError, "clean"):
            job.process([*self.args, "--guard", "temp.py"])
        self.ask.assert_not_called()

    def test_stop_at_the_last_account_check_does_not_reserve_a_call(self):
        plan = self.plan()
        self.check.return_value = self.probe
        def account(*_args):
            if self.check.called:
                Path(plan["stop_file"]).touch()
            return plan["host"]
        self.providers.side_effect = account
        with self.assertRaisesRegex(ValueError, "stopped"):
            self.execute(plan)
        self.ask.assert_not_called()
        receipt = json.loads(Path(plan["receipt"]).read_text())
        self.assertEqual(0, receipt["calls"])

    def test_abstention_is_metered_once_and_never_published(self):
        plan = self.plan()
        self.check.return_value = self.probe
        def abstain(message):
            saved = json.loads(Path(plan["receipt"]).read_text())
            self.assertEqual(("request_reserved", 1), (saved["status"], saved["calls"]))
            return "{}", [100, 10, 2]
        self.ask.side_effect = abstain
        result = self.execute(plan)
        self.assertEqual(("abstained", [100, 10, 2]), (result["status"], result["usage"]))
        self.assertFalse(result["publish"] or result["merge"])
        self.check.assert_called_once()
