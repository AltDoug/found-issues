"""Offline tests for a bounded, operator-started round. No live model, Docker or remote."""
from contextlib import nullcontext
import json
import os
from pathlib import Path
import shutil
import sys
import time
import unittest
from unittest.mock import Mock, patch

from examples import ISSUE, REGRESSION
from test_tracking import BIN, Checkout

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pilot import cases, context, inside, job, models, process, receipts, sandbox, supervised


class Supervised(Checkout):
    def setUp(self):
        super().setUp()
        self.cli("log", ISSUE)
        self.private = self.base / "trusted"
        self.private.mkdir(mode=0o700)
        self.rules = self.private / "cases.json"
        self.guard = self.private / "hidden.py"
        self.guard.write_text("import unittest\n# independent control not shown to the proposer\n")
        (self.private / "visible.py").write_text(REGRESSION)
        self.check = dict(source="reader.py", line=4, test="visible.py", guard="hidden.py",
                          case="visible.Rows.test_keep_unterminated_row", expect="lost final row")
        self.projects = [dict(root=str(self.root), checks=[self.check])]
        self.write()
        self.starting = Path.cwd()
        os.chdir(self.base)
        self.addCleanup(os.chdir, self.starting)
        self.enter(patch.dict(os.environ, self.env, clear=True))
        runner = self.base / "linux"
        runner.write_bytes(b"fixture")
        self.scan = ["--file", str(self.rules), "--native", str(BIN)]
        self.args = [*self.scan, "--linux", str(runner), "--image", "fixture@sha256:" + "a"*64,
                     "--provider", "codex", "--model", "example", "--reviewer", "none"]
        self.host = self.enter(patch.object(models, "identify", return_value={"id": "sub"}))
        self.runtime = self.enter(patch.object(sandbox, "identify", return_value={"id": "local"}))
        self.run_tests = self.enter(patch.object(sandbox, "check"))
        self.output = self.enter(patch.object(sandbox, "observe", return_value="visible-sentinel"))
        self.proposal = Mock(return_value=(
            json.dumps({"old": "return parts[:-1]", "new": "return parts[:-1] if not parts[-1] else parts"}),
            [12, 47, 6]))
        self.talk = self.enter(patch.object(models, "conversation",
                                            side_effect=lambda spec: nullcontext(self.proposal)))
        self.verdict = Mock()
        self.enter(patch.object(models, "reviewing", side_effect=lambda spec: nullcontext(self.verdict)))
        self.before = dict(failed=1, total=4, cases_id="a"*40)
        self.probe = dict(status="reproduced", before=self.before)
        self.green = dict(status="checks_passed", verified=True, attempts=1, before=self.before,
                          after=dict(self.before, failed=0), guard={"total": 2, "failed": 0})
        self.run_tests.side_effect = [self.probe, self.green]

    def enter(self, ctx):
        result = ctx.start()
        self.addCleanup(ctx.stop)
        return result

    def write(self):
        self.rules.write_text(json.dumps({"projects": self.projects}))

    def do(self, *args):
        return supervised.process(list(args))

    def plan(self):
        return self.do("plan", *self.args)

    def approved(self, plan=None):
        return self.do("run", *self.args, "--approve", (plan or self.plan())["approval"])

    def test_scan_needs_no_model_or_docker_and_rechecks_the_source(self):
        (self.root / "unrelated").write_text("work in progress")
        self.assertEqual(1, self.do("scan", *self.scan)["ready"])
        (self.root / "reader.py").write_text("uncommitted")
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])
        self.host.assert_not_called()
        self.runtime.assert_not_called()
        self.proposal.assert_not_called()
        self.run_tests.assert_not_called()

    def test_projection_and_proof_are_private_and_repeat_is_denied(self):
        self.cli("log", "display.py:1 — private-sentinel")
        before = self.git("status", "--porcelain")
        plan = self.plan()
        self.assertNotIn("private-sentinel", json.dumps(plan))
        self.assertNotIn("independent control", json.dumps(plan))
        case = plan["cases"][0]
        self.assertNotIn(case["issue"]["symptom"], case["prompt"])
        self.assertNotIn(str(self.root), case["prompt"])
        self.run_tests.assert_not_called()
        result = self.approved(plan)
        self.assertEqual("review", result["results"][0]["status"])
        self.assertEqual(1, result["calls"])
        self.assertEqual(1, self.proposal.call_count)
        self.assertTrue(Path(result["results"][0]["patch"]).is_file())
        self.assertEqual(before, self.git("status", "--porcelain"))
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])
        with self.assertRaises(ValueError):
            self.approved(plan)
        self.assertEqual(1, self.proposal.call_count)
        self.assertEqual([12, 47, 6], self.do("status")["usage"])

    def test_probe_is_repeatable_without_a_provider_or_reservation(self):
        self.run_tests.side_effect = [self.probe, dict(self.probe, before=dict(self.before, failed=2))]
        args = self.args[:self.args.index("--provider")]
        success = self.do("probe", *args)
        self.assertEqual(1, success["reproduced"])
        self.assertEqual(0, self.do("probe", *args)["reproduced"])
        self.assertEqual(0, self.do("status")["attempts"])
        self.assertEqual(1, self.do("scan", *self.scan)["ready"])
        self.host.assert_not_called()
        self.proposal.assert_not_called()

    def test_probe_is_available_after_spending_stops_and_cannot_reset_the_limit(self):
        self.approved()
        self.run_tests.side_effect = [self.probe]
        self.host.reset_mock()
        args = self.args[:self.args.index("--provider")]
        self.assertEqual(1, self.do("probe", *args, "--stop-after-tokens", "1")["reproduced"])
        self.host.assert_not_called()
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])
        self.assertEqual(1, self.proposal.call_count)
        self.assertEqual(1, self.do("status")["attempts"])

    def test_green_or_ambiguous_baseline_spends_nothing(self):
        self.run_tests.side_effect = [dict(status="blocked", reason="base already passes")]
        result = self.approved()
        self.assertEqual(0, result["calls"])
        self.assertEqual("blocked", result["results"][0]["status"])
        self.proposal.assert_not_called()

    def test_tamper_or_policy_change_invalidates_consent(self):
        plan = self.plan()
        self.guard.write_text("changed")
        with self.assertRaises(ValueError):
            self.approved(plan)
        self.git("config", "found-issues.autofix", "true")
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])
        self.run_tests.assert_not_called()
        self.proposal.assert_not_called()

    def test_two_projects_use_independent_tests_and_one_attempt_each(self):
        other = self.base / "sibling"
        shutil.copytree(self.root, other)
        self.projects.append(dict(root=str(other), checks=[self.check]))
        self.write()
        self.assertEqual((1, 3), (self.plan()["max_fixes"], self.plan()["max_calls"]))
        self.args.extend(["--max-fixes", "2"])
        self.run_tests.side_effect = [self.probe, dict(self.green, guard={"total": 1, "failed": 1}),
                                     self.probe, self.green]
        result = self.approved()
        self.assertEqual(["unverified", "review"], [r["status"] for r in result["results"]])
        self.assertEqual(2, result["calls"])
        self.assertNotIn("patch", result["results"][0])
        self.assertEqual(2, self.proposal.call_count)

    def test_stop_during_probe_prevents_the_invocation(self):
        def stop(*args):
            self.do("stop")
            return self.probe
        self.run_tests.side_effect = stop
        with self.assertRaises(ValueError):
            self.approved()
        self.proposal.assert_not_called()
        self.assertTrue(self.do("status")["paused"])

    def test_status_does_not_call_a_dead_worker_active_or_a_live_one_dead(self):
        state = job.folder(projects=[self.root])
        key = state / ("a"*64)
        key.mkdir()
        now = int(time.time())
        with receipts.exclusive(state):
            job.save(key, dict(mode="supervised", project="b"*64, calls=1, reserved=now,
                               started=now, status="request_reserved", usage=None))
            live = self.do("status")
            self.assertTrue(live["busy"])
            self.assertEqual("request_reserved", live["results"][0]["status"])
            with self.assertRaisesRegex(ValueError, "progress"):
                self.do("scan", *self.scan)
        stopped = self.do("status")
        self.assertFalse(stopped["busy"])
        self.assertEqual(1, stopped["interrupted"])
        self.assertEqual("interrupted", stopped["results"][0]["status"])
        self.assertIsNone(stopped["usage"])
        self.assertEqual(0, stopped["remaining_fixes"])
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])

    def test_bad_model_response_cannot_export_a_patch_or_spend_again(self):
        self.proposal.return_value = ("not json", [42, 0, 7])
        self.args.extend(["--follow-ups", "0"])
        first = self.approved()["results"][0]
        self.assertEqual("unverified", first["status"])
        self.assertNotIn("patch", first)
        self.assertEqual(1, self.run_tests.call_count)
        self.assertEqual(1, self.do("status")["calls_without_review"])
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])

    def failed(self, **changes):
        report = dict(status="blocked", attempts=1, visible_failed=True, reason="The regression still fails or the suite changed.",
                      before=self.before, after=dict(failed=1, total=4))
        return dict(report, **changes)

    def test_visible_failure_gets_a_correction_in_the_same_conversation(self):
        self.output.side_effect = ["first-sentinel", "visible-sentinel"]
        self.run_tests.side_effect = [self.probe, self.failed(), self.green]
        row = self.approved()["results"][0]
        self.assertEqual(("review", 2, [24, 94, 12]), (row["status"], row["calls"], row["usage"]))
        self.assertNotIn("reason", row)
        first, second = [c.args[0] for c in self.proposal.call_args_list]
        self.assertIn("first-sentinel", first)
        self.assertIn("visible-sentinel", second)
        self.assertNotIn("def rows", second)
        self.assertEqual(1, self.talk.call_count)
        status = self.do("status")
        self.assertEqual((2, 1, 3), (status["calls"], status["attempts"], status["remaining_fixes"]))
        saved = json.loads((Path(row["patch"]).parent / "answers.json").read_text())
        self.assertEqual(["unverified", "verified"], [a["status"] for a in saved])

    def test_guard_failure_is_final_and_never_described(self):
        self.run_tests.side_effect = [self.probe, self.failed(
            reason="The independent guard did not pass in full.", after=dict(failed=0, total=4),
            visible_failed=False)]
        row = self.approved()["results"][0]
        self.assertEqual(("unverified", 1), (row["status"], row["calls"]))
        self.assertEqual(1, self.proposal.call_count)

    REJECT = json.dumps(dict(verdict="reject", input="rows('')", why="objection-sentinel"))
    ACCEPT = json.dumps(dict(verdict="accept", input="", why="traced"))
    OTHER = json.dumps(dict(old="return parts[:-1]", new="return [p for p in parts if p]"))

    def review_with(self, *verdicts):
        self.args[self.args.index("none")] = "critic"
        self.verdict.side_effect = [(v, [5, 0, 1]) if isinstance(v, str) else v for v in verdicts]

    def test_a_reviewer_signs_off_with_the_approved_prompt_and_the_change_only(self):
        self.review_with(self.ACCEPT)
        plan = self.plan()
        self.assertEqual(("critic", 6, models.REVIEW),
                         tuple(plan[k] for k in ("reviewer", "max_calls", "review_instructions")))
        row = self.approved(plan)["results"][0]
        self.assertEqual(("review", True, 2, [17, 47, 7]),
                         tuple(row[k] for k in ("status", "signed_off", "calls", "usage")))
        sent = self.verdict.call_args.args[0]
        self.assertTrue(sent.startswith(plan["cases"][0]["prompt"]))
        self.assertIn("+return parts[:-1] if not parts[-1] else parts", sent)
        self.assertNotIn("independent control", sent)
        self.assertEqual(1, self.do("status")["signed_off"])

    def test_an_objection_gets_one_answer_and_a_second_review(self):
        self.review_with(self.REJECT, self.ACCEPT)
        self.proposal.side_effect = [self.proposal.return_value, (self.OTHER, [1, 0, 1])]
        self.run_tests.side_effect = [self.probe, self.green, self.green]
        row = self.approved()["results"][0]
        self.assertEqual(("review", True, 4), (row["status"], row["signed_off"], row["calls"]))
        self.assertIn("objection-sentinel", self.proposal.call_args.args[0])
        self.assertIn("for p in parts", Path(row["patch"]).read_text())

    def test_an_open_objection_keeps_the_last_passing_patch_without_a_sign_off(self):
        first = self.proposal.return_value
        # It repeats the edit, breaks the visible tests until nothing is left, or loses the request.
        for name, answers, checks, calls in (
                ("repeat", [first, first], [self.green, self.green], 3),
                ("broken", [first, (self.OTHER, [1, 0, 1]), (self.OTHER, [1, 0, 1])],
                 [self.green, self.failed(), self.failed()], 4),
                ("lost", [first, ValueError("model call ended early")], [self.green], 3),
                ("no usage", [first, KeyError("usage")], [self.green], 3),
                ("no container", [first, (self.OTHER, [1, 0, 1])],
                 [self.green, process.subprocess.TimeoutExpired("docker", 155)], 3)):
            with self.subTest(name):
                self.setUp()
                self.review_with(self.REJECT)
                self.proposal.side_effect = answers
                self.run_tests.side_effect = [self.probe, *checks]
                row = self.approved()["results"][0]
                self.assertEqual(("review", False, calls, "objection-sentinel"),
                                 (row["status"], row["signed_off"], row["calls"], row["review"]["why"]))
                self.assertEqual({"total": 2, "failed": 0}, row["guard"])
                self.assertIn("if not parts[-1]", Path(row["patch"]).read_text())
                self.assertNotIn("reason", row)
                self.assertEqual(0, self.do("status")["signed_off"])

    def test_an_objection_after_the_last_correction_still_gets_one_answer(self):
        self.review_with(self.REJECT, self.REJECT)
        good = self.proposal.return_value
        self.proposal.side_effect = [good, good, good, (self.OTHER, [1, 0, 1])]
        self.run_tests.side_effect = [self.probe, self.failed(), self.failed(), self.green, self.green]
        row = self.approved()["results"][0]
        self.assertEqual(("review", False, 6), (row["status"], row["signed_off"], row["calls"]))
        self.assertIn("for p in parts", Path(row["patch"]).read_text())
        self.setUp()
        self.review_with(self.REJECT)
        self.proposal.side_effect = [good, good, good, (self.OTHER, [1, 0, 1])]
        self.run_tests.side_effect = [self.probe, self.failed(), self.failed(), self.green, self.failed()]
        row = self.approved()["results"][0]
        self.assertEqual(("review", False, 5), (row["status"], row["signed_off"], row["calls"]))
        self.assertIn("if not parts[-1]", Path(row["patch"]).read_text())

    def test_a_lost_or_unreadable_review_keeps_the_patch_but_never_signs_it_off(self):
        for lost, usage, left in (("looks good", [17, 47, 7], 3), (ValueError("model call ended early"), None, 0),
                                  (process.NotLaunched("model call could not start"), [12, 47, 6], 3),
                                  (models.Rejected([5, 0, 1]), [17, 47, 7], 3), (OSError("cleanup"), None, 0)):
            with self.subTest(lost=lost):
                self.setUp()
                self.review_with(lost)
                row = self.approved()["results"][0]
                self.assertEqual(("review", False, None, usage),
                                 (row["status"], row["signed_off"], row["review"]["verdict"], row["usage"]))
                self.assertEqual(1, self.proposal.call_count)
                self.assertEqual(left, self.do("status")["remaining_fixes"])

    def test_no_correction_and_no_capacity_limit_the_reviews(self):
        self.review_with(self.REJECT)
        self.args.extend(["--follow-ups", "0"])
        self.assertEqual(2, self.plan()["max_calls"])
        row = self.approved()["results"][0]
        self.assertEqual((False, 2), (row["signed_off"], row["calls"]))
        self.setUp()
        self.review_with(self.ACCEPT)
        self.args.extend(["--stop-after-tokens", "60"])
        row = self.approved()["results"][0]
        self.assertEqual((False, 1), (row["signed_off"], row["calls"]))
        self.verdict.assert_not_called()

    def test_a_stop_during_a_review_ends_the_round(self):
        self.review_with()
        def stop(message):
            self.do("stop")
            raise ValueError("stopped by request")
        self.verdict.side_effect = stop
        with self.assertRaisesRegex(ValueError, "stopped"):
            self.approved()
        row, = self.do("status")["results"]
        self.assertEqual(("interrupted", None), (row["status"], row["usage"]))

    def test_no_request_starts_after_the_approval_expires(self):
        # The checkout is inspected again before each request. That can outlast the approval.
        recheck, now = cases.Selection.recheck, time.time
        for allowed in range(4):
            with self.subTest(allowed):
                self.setUp()
                self.review_with(self.REJECT, self.ACCEPT)
                self.proposal.side_effect = [self.proposal.return_value, (self.OTHER, [1, 0, 1])]
                self.run_tests.side_effect = [self.probe, self.green, self.green]
                plan, late = self.plan(), []

                def sent():
                    return self.proposal.call_count + self.verdict.call_count

                def slow(choice):
                    if sent() == allowed and self.run_tests.called:
                        late.append(job.APPROVAL_LIFETIME)
                    return recheck(choice)

                with patch.object(cases.Selection, "recheck", slow), patch.object(
                        time, "time", side_effect=lambda: now() + sum(late[:1])):
                    if not allowed:
                        with self.assertRaisesRegex(ValueError, "expired"):
                            self.approved(plan)
                    else:
                        row = self.approved(plan)["results"][0]
                        self.assertEqual(("review", False), (row["status"], row["signed_off"]))
                self.assertEqual(allowed, sent())

    def test_the_reviewer_sees_a_removed_line_break(self):
        for new in ("x=2", "x=1"):
            sent = models.review("prompt", dict(old="x=1\n", new=new))
            self.assertIn("+[no line break here", sent)
        self.assertNotIn("no line break", models.review("prompt", dict(old="x=1", new="x=2")))
        self.assertIn("-x=1\n+x=2\n", models.review("prompt", dict(old="x=1\n", new="x=2\n")))

    def test_only_a_complete_verdict_counts(self):
        self.assertEqual("accept", models.verdict("Done.\n```json\n" + self.ACCEPT + "\n```")["verdict"])
        for text in ("{}", '{"verdict": "accept"}', self.ACCEPT.replace("accept", "maybe"),
                     self.REJECT.replace("objection-sentinel", " "), self.ACCEPT.replace('"traced"', "1")):
            with self.subTest(text), self.assertRaises(ValueError):
                models.verdict(text)

    def test_corrections_stop_at_the_approved_count(self):
        self.args.extend(["--follow-ups", "1"])
        self.assertEqual(2, self.plan()["max_calls"])
        self.run_tests.side_effect = [self.probe, self.failed(), self.failed(), self.green]
        row = self.approved()["results"][0]
        self.assertEqual(("unverified", 2), (row["status"], row["calls"]))
        self.assertNotIn("patch", row)
        self.assertEqual(2, self.proposal.call_count)
        # Output for the first prompt and one correction. None after the last answer.
        self.assertEqual(2, self.output.call_count)

    def test_invalid_edits_are_corrected_without_a_test_run(self):
        good = self.proposal.return_value
        repeated = json.dumps(dict(old="parts", new="rows"))
        self.proposal.side_effect = [("nonsense", [1, 0, 1]), (repeated, [1, 0, 1]), good]
        row = self.approved()["results"][0]
        self.assertEqual(("review", 3), (row["status"], row["calls"]))
        self.assertEqual(2, self.run_tests.call_count)
        self.assertIn("only once", self.proposal.call_args_list[2].args[0])

    def test_a_radius_keeps_test_output_and_outside_matches_private(self):
        self.assertTrue(self.plan()["cases"][0]["share_output"])
        self.check.update(radius=0)
        self.write()
        plan = self.plan()
        self.assertFalse(plan["cases"][0]["share_output"])
        # Text that occurs only outside the window gets the same answer as absent text.
        for old in ("def rows(text):", "absent text"):
            verdict = job.judge(dict(guard="hidden.py"), (self.root / "reader.py").read_text(),
                                json.dumps(dict(old=old, new="x")), self.before, data=None,
                                selection=self.selected(), fresh=lambda: None, final=False)
            self.assertEqual(models.correction("match"), verdict[2])
        self.run_tests.side_effect = [self.probe, self.failed(), self.green]
        self.assertEqual("review", self.approved(plan)["results"][0]["status"])
        second = self.proposal.call_args.args[0]
        self.assertEqual(models.correction("tests"), second)
        self.output.assert_not_called()

    def selected(self):
        opts = supervised.parse(["scan", *self.scan])
        projects, opts.manifest_hash = cases.manifest(opts.file)
        state = job.folder(projects=[self.root])
        choice, = supervised.candidates(opts, projects, state, int(time.time()))[0]
        return choice

    def test_an_abstention_does_not_keep_evidence_from_an_earlier_edit(self):
        self.run_tests.side_effect = [self.probe, self.failed()]
        self.proposal.side_effect = [self.proposal.return_value, ("{}", [1, 0, 1])]
        row = self.approved()["results"][0]
        self.assertEqual(("abstained", None, None), (row["status"], row["after"], row["guard"]))
        self.assertIsNone(row["reason"])

    def test_a_rejected_correction_does_not_keep_earlier_evidence_or_lose_the_answer(self):
        self.run_tests.side_effect = [self.probe, self.failed()]
        self.proposal.side_effect = [self.proposal.return_value, models.Rejected([1, 2, 3])]
        row = self.approved()["results"][0]
        self.assertEqual(("unverified", None, [13, 49, 9]), (row["status"], row["after"], row["usage"]))
        state = job.folder(projects=[self.root]) / row["id"]
        self.assertEqual(1, len(json.loads((state / "answers.json").read_text())))

    def test_lost_test_output_still_allows_a_correction(self):
        self.output.side_effect = ValueError("isolated check failed or exceeded its output limit")
        self.run_tests.side_effect = [self.probe, self.failed(), self.green]
        self.assertEqual("review", self.approved()["results"][0]["status"])

    def test_an_answer_is_saved_before_its_check_can_fail(self):
        self.run_tests.side_effect = [self.probe, ValueError("isolated check failed")]
        with self.assertRaisesRegex(ValueError, "isolated"):
            self.approved()
        row, = self.do("status")["results"]
        self.assertEqual(("interrupted", 1, [12, 47, 6]), (row["status"], row["calls"], row["usage"]))
        saved, = json.loads((job.folder(projects=[self.root]) / row["id"] / "answers.json").read_text())
        self.assertIn("return parts", saved["text"])

    def test_a_scattered_change_is_told_the_scope_rule(self):
        self.run_tests.side_effect = [self.probe, self.failed(
            attempts=0, after=None, visible_failed=False, out_of_scope=True,
            reason="Need one contiguous change at the cited line and a replayable patch up to 64 KiB."), self.green]
        self.assertEqual("review", self.approved()["results"][0]["status"])
        self.assertIn("one unbroken run", self.proposal.call_args.args[0])

    def test_token_threshold_also_stops_corrections(self):
        self.args.extend(["--stop-after-tokens", "60"])
        self.run_tests.side_effect = [self.probe, self.failed(), self.green]
        row = self.approved()["results"][0]
        self.assertEqual(("unverified", 1), (row["status"], row["calls"]))

    def test_lost_correction_makes_all_usage_unknown(self):
        self.run_tests.side_effect = [self.probe, self.failed()]
        self.proposal.side_effect = [self.proposal.return_value, ValueError("model call ended early")]
        with self.assertRaisesRegex(ValueError, "ended early"):
            self.approved()
        status = self.do("status")
        self.assertEqual((2, 1, 0), (status["calls"], status["unknown_usage"], status["remaining_fixes"]))

    def test_cooled_down_clone_needs_review_and_cannot_repeat_same_attempt(self):
        result = self.approved()["results"][0]
        later = result["finished"] + receipts.DAY + 2
        with patch.object(time, "time", return_value=later):
            self.assertEqual(4, self.do("status")["remaining_fixes"])
            self.assertEqual(0, self.do("scan", *self.scan)["ready"])
            self.cli("log", "display.py:2 — format the count")
            self.projects[0]["checks"].append(dict(self.check, source="display.py", line=2))
            self.write()
            self.assertEqual(0, self.do("scan", *self.scan)["ready"])
            self.do("outcome", result["id"], "declined", "--seconds", "12")
            self.assertEqual(1, self.do("scan", *self.scan)["ready"])
            self.assertEqual(12, self.do("status")["review_seconds"])
            with self.assertRaises(ValueError):
                self.do("outcome", result["id"], "declined", "--seconds", "0")

    def test_matching_remotes_cannot_spend_twice(self):
        self.git("remote", "add", "origin", "https://example.invalid/team/project.git")
        other = self.base / "second-copy"
        shutil.copytree(self.root, other)
        self.projects.append(dict(root=str(other), checks=[self.check]))
        self.write()
        self.args.extend(["--max-fixes", "2"])
        self.assertEqual((1, 3), (self.plan()["max_fixes"], self.plan()["max_calls"]))
        self.proposal.return_value = ("{}", [12, 3, 4])
        self.approved()
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])

    def test_old_text_must_fit_in_the_approved_window(self):
        self.check.update(radius=0)
        self.write()
        self.proposal.return_value = (json.dumps(dict(old=(self.root / "reader.py").read_text(),
                                                      new="return []")), [17, 1, 4])
        result = self.approved()["results"][0]
        self.assertEqual("unverified", result["status"])
        self.assertNotIn("patch", result)
        self.assertEqual(1, self.run_tests.call_count)

    def test_landing_on_a_local_feature_branch_is_not_remote_evidence(self):
        self.git("remote", "add", "origin", "https://example.invalid/team/project.git")
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        self.git("symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main")
        self.git("switch", "-qc", "example-feature")
        result = self.approved()["results"][0]
        self.git("apply", result["patch"])
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "reviewed", "--", "reader.py")
        revision = self.git("rev-parse", "HEAD").decode().strip()
        land = ["outcome", result["id"], "landed", "--root", str(self.root),
                "--seconds", "42", "--commit", revision]
        with self.assertRaises(ValueError):
            self.do(*land)
        self.git("branch", "-M", "main")
        with self.assertRaises(ValueError):
            self.do(*land)
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        accepted = self.do(*land)
        self.assertEqual("refs/heads/main", accepted["landed_branch"])
        # Keep local HEAD on the fix, while the fetched default branch reverts it.
        revert = self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                          "commit-tree", "HEAD^^{tree}", "-p", "HEAD", "-m", "revert").strip()
        self.git("update-ref", "refs/remotes/origin/main", revert.decode())
        with patch.object(time, "time", return_value=accepted["due"]):
            with self.assertRaisesRegex(ValueError, "remote"):
                self.do("outcome", result["id"], "held", "--root", str(self.root), "--confirm-retested")
            self.assertEqual(0, self.do("status")["seven_day_fixes"])

    def test_a_stop_after_reservation_before_launch_reports_zero_calls(self):
        save = job.save

        def stop_on_reservation(directory, row):
            save(directory, row)
            if row["status"] == "request_reserved":
                self.do("stop")

        with patch.object(job, "save", side_effect=stop_on_reservation):
            with self.assertRaisesRegex(ValueError, "stopped"):
                self.approved()
        self.proposal.assert_not_called()
        self.do("resume")
        status = self.do("status")
        self.assertEqual((0, 0, 4), (status["calls"], status["unknown_usage"], status["remaining_fixes"]))
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])

    def test_invocation_refused_before_spawn_is_free_but_an_unknown_invocation_is_not(self):
        def refuse(message):
            self.do("stop")
            process.check_stop(job.folder(projects=[self.root]) / "STOP", before_launch=True)
        self.proposal.side_effect = refuse
        with self.assertRaisesRegex(ValueError, "stopped"):
            self.approved()
        self.assertEqual(0, self.do("status")["calls"])

    def test_missing_executable_does_not_consume_the_daily_limit(self):
        def missing(message):
            process.invoke([str(self.base / "absent")], cwd=self.base, env={}, label="model call")
        self.proposal.side_effect = missing
        with self.assertRaises((OSError, ValueError)):
            self.approved()
        status = self.do("status")
        self.assertEqual((0, 0, 4), (status["calls"], status["unknown_usage"], status["remaining_fixes"]))
        self.assertEqual(0, self.do("scan", *self.scan)["ready"])

    def test_nonzero_exit_after_spawn_is_still_a_reserved_call(self):
        def exited(message):
            process.invoke([sys.executable, "-IB", "-c", "raise SystemExit(1)"], cwd=self.base, env={})
        self.proposal.side_effect = exited
        with self.assertRaisesRegex(ValueError, "failed"):
            self.approved()
        status = self.do("status")
        self.assertEqual((1, 1, 0), (status["calls"], status["unknown_usage"], status["remaining_fixes"]))

    def test_interrupted_export_stays_pending_even_after_the_cooldown(self):
        link = os.link

        def interrupt(src, dest):
            link(src, dest)
            raise KeyboardInterrupt

        with patch.object(job.os, "link", side_effect=interrupt), self.assertRaises(KeyboardInterrupt):
            self.approved()
        with patch.object(time, "time", return_value=time.time() + receipts.DAY + 5):
            status = self.do("status")
            self.assertEqual(1, status["awaiting_review"])
            self.assertEqual(0, status["reviews"])
            self.cli("log", "display.py:2 — format the count")
            self.projects[0]["checks"].append(dict(self.check, source="display.py", line=2))
            self.write()
            self.assertEqual(0, self.do("scan", *self.scan)["ready"])
            row, = status["results"]
            self.assertTrue(row["incomplete_export"])
            self.do("outcome", row["id"], "declined", "--seconds", "2")
            self.assertEqual(1, self.do("scan", *self.scan)["ready"])

    def test_executable_source_mode_is_bound_to_the_projection_and_diff(self):
        (self.root / "reader.py").chmod(0o700)
        self.git("add", "reader.py")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "executable reader")
        plan = self.plan()
        result = self.approved(plan)
        spec, data, _ = self.run_tests.call_args.args
        checkout = self.base / "isolated"
        checkout.mkdir()
        inside.project_files(checkout, spec, data["files"])
        self.assertTrue(os.access(checkout / "reader.py", os.X_OK))
        self.assertFalse(os.access(checkout / "visible.py", os.X_OK))
        self.assertIn(" 100755\n", Path(result["results"][0]["patch"]).read_text())
        with self.assertRaisesRegex(ValueError, "changed"):
            inside.project_files(checkout, dict(spec, source_executable=False), data["files"])
        with self.assertRaisesRegex(ValueError, "changed"):
            inside.project_files(checkout, spec, dict(data["files"], unexpected="unapproved"))

    def test_fetched_branch_losing_execute_permission_is_not_a_durable_fix(self):
        self.git("branch", "-M", "main")
        self.git("remote", "add", "origin", "https://example.invalid/team/project.git")
        self.git("symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main")
        identity = ["-c", "user.name=Fixture", "-c", "user.email=test@example.org"]
        (self.root / "reader.py").chmod(0o700)
        self.git(*identity, "commit", "-qm", "executable reader", "--", "reader.py")
        row = self.approved()["results"][0]
        self.git("apply", row["patch"])
        self.git(*identity, "commit", "-qm", "land", "--", "reader.py")
        commit = self.git("rev-parse", "HEAD").decode().strip()
        self.git("update-ref", "refs/remotes/origin/main", commit)
        accepted = self.do("outcome", row["id"], "landed", "--root", str(self.root),
                           "--seconds", "1", "--commit", commit)
        self.git("update-index", "--chmod=-x", "reader.py")
        tree = self.git("write-tree").decode().strip()
        tip = self.git(*identity, "commit-tree", tree, "-p", commit, "-m", "lost mode").decode().strip()
        self.git("restore", "--staged", "reader.py")
        self.git("update-ref", "refs/remotes/origin/main", tip)
        with patch.object(time, "time", return_value=accepted["due"]):
            with self.assertRaisesRegex(ValueError, "remote"):
                self.do("outcome", row["id"], "held", "--root", str(self.root), "--confirm-retested")
            self.assertEqual(0, self.do("status")["seven_day_fixes"])
            self.assertIs(True, accepted["source_executable"])

    def test_review_landing_and_a_week_later_are_three_different_events(self):
        result = self.approved()["results"][0]
        action = ["outcome", result["id"]]
        land = [*action, "landed", "--root", str(self.root), "--seconds", "20", "--commit"]
        held = [*action, "held", "--root", str(self.root)]
        with self.assertRaises(ValueError):
            self.do(*land, self.git("rev-parse", "HEAD").decode().strip())
        self.git("apply", result["patch"])
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-qm", "reviewed", "--", "reader.py")
        revision = self.git("rev-parse", "HEAD").decode().strip()
        accepted = self.do(*land, revision)
        self.assertEqual(0, self.do("status")["seven_day_fixes"])
        with self.assertRaises(ValueError):
            self.do(*held, "--confirm-retested")
        with patch.object(time, "time", return_value=accepted["due"]):
            self.assertEqual([result["id"]], self.do("status")["due"])
            with self.assertRaises(ValueError):
                self.do(*held)
            original = (self.root / "reader.py").read_bytes()
            (self.root / "reader.py").write_bytes(b"drift")
            with self.assertRaises(ValueError):
                self.do(*held, "--confirm-retested")
            (self.root / "reader.py").write_bytes(original)
            (self.root / "reader.py").chmod(0o700)
            with self.assertRaises(ValueError):
                self.do(*held, "--confirm-retested")
            (self.root / "reader.py").chmod(0o600)
            self.do(*held, "--confirm-retested")
            self.assertEqual(1, self.do("status")["seven_day_fixes"])
            self.assertEqual(18, self.do("status")["tokens_per_durable_fix"])
            self.do(*action, "regressed")
            self.assertEqual(1, self.do("status")["regressions"])
            self.assertIsNone(self.do("status")["tokens_per_durable_fix"])

    def test_declines_a_moved_ticket_between_baseline_and_spend(self):
        def changed(*_args):
            self.guard.write_text("# changed since consent\n")
            return self.probe
        self.run_tests.side_effect = changed
        with self.assertRaisesRegex(ValueError, "changed"):
            self.approved()
        self.assertEqual(0, self.do("status")["calls"])
        self.proposal.assert_not_called()

    def test_stop_control_respects_an_unrelated_stop_file(self):
        stop = job.folder(projects=[self.root]) / "STOP"
        stop.write_bytes(b"other reason")
        self.do("stop")
        with self.assertRaises(ValueError):
            self.do("resume")
        self.assertEqual(b"other reason", stop.read_bytes())
        stop.unlink()
        self.do("stop")
        with self.assertRaisesRegex(ValueError, "stopped"):
            self.plan()
        self.do("resume")
        self.assertFalse(self.do("status")["paused"])

    def test_a_usage_threshold_stops_between_projects(self):
        other = self.base / "sibling"
        shutil.copytree(self.root, other)
        self.projects.append(dict(root=str(other), checks=[self.check]))
        self.write()
        self.args.extend(["--max-fixes", "2", "--stop-after-tokens", "65"])
        result = self.approved()
        self.assertEqual(("stopped", 1), (result["status"], result["calls"]))
        self.assertEqual(65, self.do("status")["tokens_last_24h"])
        self.assertEqual(1, self.proposal.call_count)
        self.assertEqual("idle", self.plan()["status"])

    def test_submitted_prompt_is_bounded_even_when_the_ledger_is_verbose(self):
        self.check.update(radius=0)
        self.write()
        prompt = self.plan()["cases"][0]["prompt"]
        self.assertIn("Cited line: reader.py:4\n", prompt)
        self.assertIn(" reader.py lines 4-4 of ", prompt)
        self.assertNotIn("def rows", prompt.split("tests in visible.py")[0])
        for bad in [dict(radius=17), dict(radius=True), dict(source="../escape"),
                    dict(test="x/visible.py"), dict(guard="Visible.py")]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                cases.validate(dict(self.check, **bad))
        self.rules.chmod(0o666)
        with self.assertRaises(ValueError):
            self.plan()


class Limits(unittest.TestCase):
    def test_excerpts_follow_lf_boundaries_even_with_other_unicode_separators(self):
        for separator in ("\f", "\v", "\r", "\x85", "\u2028"):
            text = "prefix" + separator + "outside-window\ncited\r\nnext"
            self.assertEqual([(2, "cited\r\n")], context.excerpts(text, 2, radius=0))
        for radius in (0, None):
            with self.assertRaises(ValueError):
                context.excerpts("one\n", 2, radius=radius)

    def test_unverified_check_and_unverified_round_exit_nonzero(self):
        self.assertEqual(1, supervised.exit_code(dict(status="probe", reproduced=0, results=[{}])))
        self.assertEqual(1, supervised.exit_code(dict(status="finished", results=[dict(status="blocked")])))
        self.assertEqual(0, supervised.exit_code(dict(status="finished", results=[dict(status="review")])))
        self.assertEqual(1, supervised.exit_code(dict(status="stopped", results=[])))

    def test_unknown_usage_and_sliding_windows(self):
        now = 2000000000
        row = dict(status="blocked", started=now, calls=1, reserved=now,
                   project="a"*64, usage=[1, 2, 3])
        self.assertEqual(0, receipts.capacity([row]*4, now)[0])
        self.assertEqual(0, receipts.capacity([dict(row, usage=None)], now)[0])
        self.assertEqual(3, receipts.capacity([row], now+receipts.DAY-1)[0])
        self.assertEqual((4, set(), set()), receipts.capacity([row], now+receipts.DAY))

    def test_duplicate_location_is_not_a_unique_check(self):
        row = dict(path="reader.py", line=4, status="open", fix_tag="small")
        with self.assertRaisesRegex(ValueError, "unique"):
            cases.match([row, dict(row, fix_tag=None)], {"source": row["path"], "line": 4})
