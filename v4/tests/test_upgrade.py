"""Offline transition from the old combined switch to tracking only."""
import json
import os
import time

from examples import ISSUE, SEEDED
from test_fix import ProofFixture
from test_tracking import Checkout

TWO = SEEDED + "- [open] 2026-12-21 display.py:1 — missing caption\n"


class Upgrade(Checkout):
    def setUp(self):
        super().setUp()
        self.git("remote", "add", "origin", "git@github.com:example/peer.tools.git")
        self.git("config", "--global", "found-issues.autofix", "true")
        self.state = self.base / "old state"
        self.env["FOUND_ISSUES_STATE_DIR"] = str(self.state)
        self.bucket = self.state / "autofix/example__peer.tools"
        self.write_ledger(SEEDED.encode())
        self.before = self.git("status", "--porcelain")

    def add_job(self, group="queue", location="reader.py:4", number=1, kind="spot"):
        name = f"20261221-102030-{number:05d}"
        item = self.bucket / group / name
        item.parent.mkdir(parents=True, exist_ok=True)
        item.write_text(f"id={name}\nkind={kind}\nroot={self.root}\nslug=example/peer.tools\n"
                        f"loc={location}\nentry=private-sentinel\n")
        return item

    def test_inspection_and_first_visit_cannot_grant_automation(self):
        config = self.root / ".git/config"
        before = config.read_bytes()
        self.assertIn("upgrade", self.cli())
        result = self.cli("upgrade")
        self.assertIn("paused", result)
        self.assertIn("--track-only", result)
        self.assertIn("rollback", result.lower())
        self.assertEqual(before, config.read_bytes())
        self.assertFalse(self.state.exists())
        for name in ("--auto", "--merge", "--apply", "--start", "--track-only=yes"):
            self.reject("upgrade", name)
        self.assertEqual(before, config.read_bytes())
        self.assertEqual(self.before, self.git("status", "--porcelain"))

    def test_remember_tracking_per_clone_and_destination_never_as_permission(self):
        cfg = self.base / ".gitconfig"
        before = cfg.read_bytes()
        self.assertIn("confirmed", self.cli("upgrade", "--track-only"))
        local = self.root / ".git/config"
        saved = local.read_bytes()
        self.assertIn("confirmed", self.cli("upgrade", "--track-only"))
        self.assertEqual(saved, local.read_bytes())
        self.assertEqual(before, cfg.read_bytes())
        self.assertEqual(b"true\n", self.git("config", "--get", "found-issues.autofix"))
        self.assertNotIn("--track-only", self.cli("upgrade"))
        self.assertNotIn("upgrade", self.cli())
        self.assertIn("3.x workers can still run", self.cli())
        other = self.base / "linked"
        self.git("worktree", "add", "--detach", "-q", str(other), "HEAD")
        self.assertIn("confirmed", self.cli("upgrade", cwd=other))
        clone = self.base / "another"
        self.git("clone", "-q", "--local", str(self.root), str(clone))
        self.git("-C", str(clone), "remote", "set-url", "origin", "git@github.com:example/peer.tools.git")
        self.assertIn("--track-only", self.cli("upgrade", cwd=clone))
        self.git("remote", "set-url", "--push", "origin", "https://github.com/example/different")
        self.assertIn("--track-only", self.cli("upgrade"))
        self.assertIn("confirmed", self.cli("upgrade", "--track-only"))
        self.git("remote", "set-url", "origin", "https://github.com/example/new")
        self.assertIn("--track-only", self.cli("upgrade"))
        self.assertEqual(SEEDED, self.ledger.read_text())

    def test_no_prompt_when_legacy_is_off_or_policy_unknown(self):
        for value in ["false", "invalid"]:
            self.git("config", "found-issues.autofix", value)
            self.assertNotIn("--track-only", self.cli("upgrade"))
            self.assertNotIn("upgrade", self.cli())
            self.reject("upgrade", "--track-only")
        self.git("config", "found-issues.autofix", "true")
        self.git("config", "found-issues.readonly", "true")
        self.reject("upgrade", "--track-only")
        self.assertNotIn("upgrade", self.cli())
        self.assertNotIn("v4tracking", (self.root / ".git/config").read_text().lower())

    def test_no_offer_for_disabled_legacy_or_unidentified_destination(self):
        self.env["FOUND_ISSUES_AUTOFIX"] = "off"
        def quiet():
            self.assertNotIn("upgrade", self.cli())
            self.assertNotIn("--track-only", self.cli("upgrade"))
            self.reject("upgrade", "--track-only")
        quiet()
        del self.env["FOUND_ISSUES_AUTOFIX"]
        marker = self.state / "autofix/disabled"
        marker.parent.mkdir(parents=True)
        marker.touch()
        quiet()
        marker.unlink()
        self.assertIn("--track-only", self.cli("upgrade"))
        self.git("remote", "set-url", "--push", "origin", "./publish.git")
        quiet()
        self.git("remote", "remove", "origin")
        quiet()
        self.git("remote", "add", "origin", "https://example.org/owner/project")
        quiet()

    def test_legacy_paths_are_normalized_without_following_recorded_paths(self):
        self.write_ledger(TWO.encode())
        for location in ("./reader.py:4", "/old/checkout/reader.py:4",
                         "reader.py:4-7", ".\\reader.py:4"):
            old = self.add_job(location=location)
            old.write_text(old.read_text().replace(str(self.root), "/old/checkout"))
            self.assertIn("1 queued", self.cli("upgrade"))
            self.assertNotIn("ticket", json.loads(self.cli("review", "3")), location)
            self.assertIn("ticket", json.loads(self.cli("review", "4")), location)
        self.add_job(location="src/../reader.py:4")
        self.assertIn("unknown", self.cli("upgrade"))
        self.assertNotIn("ticket", json.loads(self.cli("review", "4")))
        old = self.add_job(location="display.py:1")
        with old.open("a") as stream:
            stream.write("key=reader.py:4:private-sentinel\n")
        self.assertNotIn("ticket", json.loads(self.cli("review", "3")))

    def test_active_pr_reference_without_any_queue_or_ledger_annotation(self):
        self.write_ledger(TWO.encode())
        item = self.bucket / "inflight/3188888888"
        item.parent.mkdir(parents=True)
        now = int(time.time())
        for when in (now, now - 13 * 86400):
            data = f"key=reader.py:4:private-sentinel:truncated\npr=245\nts={when}\n"
            item.write_text(data)
            report = self.cli("upgrade")
            self.assertIn("1 PR", report)
            self.assertNotIn("private-sentinel", report)
            self.assertNotIn("ticket", json.loads(self.cli("review", "3")))
            self.assertIn("ticket", json.loads(self.cli("review", "4")))
            self.assertEqual(data, item.read_text())
        item.write_text(f"key=reader.py:4:expired\npr=245\nts={now - 15 * 86400}\n")
        self.assertIn("ticket", json.loads(self.cli("review", "3")))
        self.assertTrue(item.exists())
        item.write_text("key=reader.py:4:partial\npr=245\n")
        self.assertNotIn("ticket", json.loads(self.cli("review", "3")))
        self.assertIn("unknown", self.cli("upgrade"))

    def test_nested_project_and_legacy_git_user_url(self):
        self.git("remote", "set-url", "origin", "https://test-user@github.com/example/peer.tools.git")
        self.add_job(location="sub/reader.py:4")
        report = self.cli("upgrade")
        self.assertIn("1 queued", report)
        self.assertNotIn("test-user", report)
        sub = self.root / "sub"
        (sub / "docs").mkdir(parents=True)
        (sub / "docs/found-issues.md").write_text(SEEDED)
        (sub / "reader.py").write_bytes((self.root / "reader.py").read_bytes())
        self.git("add", "sub")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-q", "-m", "nested")
        self.assertIn("ticket", json.loads(self.cli("review", "3")))
        self.assertNotIn("ticket", json.loads(self.cli("review", "3", cwd=sub)))
        self.add_job(location="reader.py:4")
        self.assertNotIn("ticket", json.loads(self.cli("review", "3")))
        self.assertIn("ticket", json.loads(self.cli("review", "3", cwd=sub)))

    def test_queue_can_block_a_duplicate_without_changing_or_leaking_evidence(self):
        old = self.add_job()
        active = self.add_job("running", "reader.py:2", 2)
        with active.open("a") as log:
            log.write(f"pr=123\nwt={self.root}/.claude/worktrees/fi-sample\n")
        original = {p: p.read_bytes() for p in [old, active]}
        self.write_ledger(TWO.encode())
        for args in [(), ("--track-only",)]:
            report = self.cli("upgrade", *args)
            self.assertIn("1 queued", report)
            self.assertIn("1 running", report)
            self.assertIn("1 PR", report)
            self.assertIn("1 worktree", report)
            self.assertNotIn("fi-sample", report)
            self.assertNotIn("private-sentinel", report)
        self.assertIn("3.x", self.cli("review", "3"))
        self.assertEqual(4, json.loads(self.cli("review", "next"))["issue"]["line_no"])
        self.assertEqual(original, {p: p.read_bytes() for p in original})
        old.unlink()
        self.assertNotIn("ticket", json.loads(self.cli("review", "3")))
        self.assertIn("ticket", json.loads(self.cli("review", "4")))
        sweep = self.add_job("queue", "sweep", 3, "sweep")
        blocked = json.loads(self.cli("review", "next"))
        self.assertEqual("blocked", blocked["status"])
        self.assertIn("3.x", blocked["reason"])
        self.assertIn("Already recorded", self.cli("log", ISSUE))
        self.assertEqual(TWO.encode(), self.ledger.read_bytes())
        self.assertTrue(sweep.exists())
        self.assertEqual(self.before, self.git("status", "--porcelain"))

    def test_records_already_in_progress_do_not_consume_the_source_check_limit(self):
        self.add_job()
        backlog = "".join(f"- [open] [!] 2026-12-21 reader.py:2 — problem {n}\n"
                          for n in range(34))
        self.write_ledger((backlog + TWO).encode())
        self.assertEqual("display.py", json.loads(self.cli("review", "next"))["issue"]["path"])

    def test_malformed_work_never_counts_as_an_empty_queue(self):
        work = self.add_job()
        work.write_text("unexpected private-sentinel")
        for bad in ("partial", "link", "fifo"):
            if bad != "partial":
                work.unlink()
                if bad == "link":
                    work.symlink_to(self.root / "reader.py")
                else:
                    os.mkfifo(work)
            info = self.cli("upgrade")
            self.assertIn("unknown", info.lower())
            self.assertNotIn("0 queued", info)
            self.assertNotIn("private-sentinel", info)
            self.assertEqual("blocked", json.loads(self.cli("review", "3"))["status"])
            self.assertEqual(1, len(json.loads(self.cli("list", "--json"))))

    def test_remote_alias_and_mirror_never_hide_matching_work(self):
        self.add_job()
        for remote, replacement in [("mirror:example/peer.tools.git/", "https://github.com/"),
                                    ("git@github.com:example/peer.tools.git", "file:///offline/")]:
            prefix = remote.split("example/")[0]
            self.git("config", "url." + replacement + ".insteadOf", prefix)
            self.git("remote", "set-url", "origin", remote)
            self.assertIn("1 queued", self.cli("upgrade"))
            self.assertNotIn("ticket", json.loads(self.cli("review", "3")))

    def test_existing_unknown_choice_and_unreadable_destination_are_preserved(self):
        config = self.root / ".git/config"
        self.git("config", "--local", "found-issues.v4tracking", "mine")
        before = config.read_bytes()
        self.reject("upgrade", "--track-only")
        self.assertEqual(before, config.read_bytes())
        self.git("config", "--unset", "found-issues.v4tracking")
        self.git("remote", "set-url", "--add", "origin", "https://github.com/second/target")
        before = config.read_bytes()
        self.assertNotIn("--track-only", self.cli("upgrade"))
        self.reject("upgrade", "--track-only")
        self.assertEqual(before, config.read_bytes())
        self.assertNotIn("target", self.cli("upgrade"))

    def test_acknowledgement_never_follows_a_shared_config_link(self):
        linked = self.base / "worktree"
        self.git("worktree", "add", "--detach", "-q", str(linked), "HEAD")
        config = self.root / ".git/config"
        external = self.base / "external-config"
        config.rename(external)
        config.symlink_to(external)
        before = external.read_bytes()
        for cwd in (self.root, linked):
            self.assertNotIn("--track-only", self.cli("upgrade", cwd=cwd))
            self.reject("upgrade", "--track-only", cwd=cwd)
            self.assertTrue(config.is_symlink())
            self.assertEqual(before, external.read_bytes())

    def test_queue_and_open_pr_guards_respect_git_path_case_policy(self):
        item = self.add_job(location="READER.PY:4")
        for folder in ("queue", "inflight"):
            if folder == "inflight":
                item.unlink()
                ref = self.bucket / "inflight/245"
                ref.parent.mkdir()
                ref.write_text(f"key=READER.PY:4:old\npr=245\nts={int(time.time())}\n")
            for value, allowed in (("false", True), ("true", False)):
                self.git("config", "core.ignorecase", value)
                self.assertEqual(allowed, "ticket" in json.loads(self.cli("review", "3")))


class ConcurrentUpgrade(ProofFixture):
    def test_legacy_work_arriving_after_a_ticket_blocks_an_attempt(self):
        self.git("remote", "add", "origin", "https://github.com/example/peer.tools")
        self.assertEqual("reproduced", self.proof(candidate=False)["status"])
        queue = self.base / ".claude/found-issues/autofix/example__peer.tools/queue"
        queue.mkdir(parents=True)
        path = queue / "20261221-100101-00456"
        path.write_text(f"id={path.name}\nkind=spot\nroot={self.root}\n"
                        "slug=example/peer.tools\nloc=reader.py:1-4\n")
        result = self.proof()
        self.assertEqual(("blocked", 0), (result["status"], result["attempts"]))
        self.assertNotIn("before", result)
        self.untouched()
