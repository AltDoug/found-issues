"""Black-box preview checks. Each test uses a private Git repository and home."""
import concurrent.futures
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from examples import HEADER, ISSUE, SEEDED, SIBLINGS, seed

BIN = Path(os.environ.get("FI_PREVIEW", Path(__file__).resolve().parents[1]
                          / "target/release/found-issues")).resolve()


class Checkout(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="found issues ")
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name).resolve()
        self.root = self.base / "project"
        seed(self.root, "capture")
        self.ledger = self.root / "docs/found-issues.md"
        self.env = {"PATH": os.environ["PATH"], "HOME": str(self.base),
                    "GIT_CONFIG_NOSYSTEM": "1", "LC_ALL": "C", "NO_COLOR": "1"}
        self.git("init", "-q")
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                 "commit", "-q", "-m", "start")

    def call(self, *args, cwd=None, env=None, stdin=b""):
        return subprocess.run(args, env=env or self.env, cwd=cwd or self.root, input=stdin,
                              capture_output=True, timeout=12)

    def git(self, *args, **opts):
        r = self.call("git", *args, **opts)
        self.assertEqual(0, r.returncode, r.stderr)
        return r.stdout

    def cli(self, *args, **opts):
        r = self.call(BIN, *args, **opts)
        self.assertEqual(0, r.returncode, r.stderr)
        self.assertEqual(b"", r.stderr)
        return r.stdout.decode()

    def reject(self, *args, **opts):
        r = self.call(BIN, *args, **opts)
        self.assertNotEqual(r.returncode, 0)
        self.assertEqual(b"", r.stdout)
        self.assertTrue(r.stderr)
        return r.stderr.decode()

    def write_ledger(self, data):
        self.ledger.parent.mkdir(exist_ok=True)
        self.ledger.write_bytes(data)


class Tracking(Checkout):
    def test_a_literal_parenthesis_in_a_legacy_suggestion_does_not_duplicate_the_issue(self):
        data = (SEEDED.rstrip() + " (suggested: preserve ( here) (fix: small)\n").encode()
        self.write_ledger(data)
        self.assertIn("Already recorded", self.cli("log", ISSUE))
        self.assertEqual(data, self.ledger.read_bytes())

    def test_empty_inbox_is_quiet_until_asked(self):
        before = self.git("status", "--porcelain")
        self.assertIn("No open issues", self.cli())
        self.assertIn("Tracking only", self.cli())
        self.assertEqual([], json.loads(self.cli("list", "--json")))
        self.assertEqual(0, json.loads(self.cli("list", "--summary"))["open"])
        self.assertFalse(self.ledger.parent.exists())
        self.assertEqual(before, self.git("status", "--porcelain"))

    def test_capture_and_recall_without_any_cli_on_path_except_git(self):
        bin_dir = self.base / "bin"
        bin_dir.mkdir()
        import shutil
        (bin_dir / "git").symlink_to(shutil.which("git"))
        self.env.update(PATH=str(bin_dir), CLAUDE_PROJECT_DIR=str(self.base))
        self.assertIn("Recorded", self.cli("log", ISSUE))
        data = self.ledger.read_bytes()
        self.assertTrue(data.decode().endswith(ISSUE + "\n"))
        self.assertIn("Already recorded", self.cli("log", ISSUE))
        self.assertEqual(data, self.ledger.read_bytes())
        self.assertIn("reader.py:4", self.cli())
        rows = json.loads(self.cli("list", "--json"))
        self.assertEqual((1, "reader.py", 4, None), (len(rows), rows[0]["path"],
                         rows[0]["line"], rows[0]["fix_tag"]))
        self.assertIn("three rows", self.cli("list", "--path", "reader.py"))
        self.assertNotIn("three rows", self.cli("list", "--path", "reader.py.bak"))
        self.assertEqual(b"?? docs/\n", self.git("status", "--porcelain"))

    def test_legacy_ledger_preserves_every_byte_and_detects_different_symptoms(self):
        old = ("# History\r\n\r\n- [fixed] 2025-01-01 " + ISSUE
               + "\r\n- [open] 2026-01-02 reader.py:4 — a separate problem").encode()
        alternate = self.root / ".found-issues.md"
        alternate.write_bytes(old)
        self.cli("log", "--critical", ISSUE)
        data = alternate.read_bytes()
        self.assertTrue(data.startswith(old + b"\r\n- [open] [!] "))
        self.assertTrue(data.endswith((ISSUE + "\r\n").encode()))
        self.assertFalse(self.ledger.exists())
        self.assertIn("Already recorded", self.cli("log", ISSUE))
        self.assertEqual(data, alternate.read_bytes())
        self.assertEqual(2, len(json.loads(self.cli("list", "--json"))))

    def test_deferred_or_annotated_duplicates_cannot_restart_work(self):
        for status in ("open", "deferred"):
            original = (HEADER + "- [" + status + "] 2025-02-03 " + ISSUE
                        + " (suggested: keep last) (PR: owner/repo#123) (hold: wait)\n").encode()
            self.write_ledger(original)
            self.assertIn("Already recorded", self.cli("log", ISSUE))
            self.assertEqual(original, self.ledger.read_bytes())

    def test_legacy_dot_paths_and_ranges_cannot_escape_a_hold(self):
        for loc in ("./reader.py:4", "././reader.py:4-4", "reader.py:4-4", "reader.py:4-5"):
            with self.subTest(location=loc):
                old = "- [deferred] 2026-12-19 " + ISSUE.replace("reader.py:4", loc) + " (hold: wait)\n"
                self.write_ledger(old.encode())
                self.assertIn("Already recorded", self.cli("log", ISSUE))
                self.assertEqual(old.encode(), self.ledger.read_bytes())
                self.write_ledger((SEEDED + old).encode())
                self.assertNotIn("ticket", json.loads(self.cli("review", "3")))
                self.assertIn("Recorded", self.cli("log", "reader.py:4 — a different symptom"))
                self.assertEqual(5, json.loads(self.cli("review", "next"))["issue"]["line_no"])

    def test_aliases_keep_legacy_json_and_never_resolve_parent_paths(self):
        original = SEEDED.replace("reader.py:4", "././reader.py:4-4")
        self.write_ledger(original.encode())
        row, = json.loads(self.cli("list", "--json"))
        self.assertEqual(("././reader.py", 4, 4), (row["path"], row["line"], row["line_end"]))
        for lookup in ("reader.py", "./reader.py"):
            result = json.loads(self.cli("list", "--summary", "--path", lookup))
            self.assertEqual(1, result["open"])
            item, = result["items"]
            self.assertEqual(("reader.py", 4, 4), (item["path"], item["line"], item["line_end"]))
        self.assertIn("ticket", json.loads(self.cli("review", "3")))
        for path in ("./../reader.py", ".//reader.py", "./.git/config"):
            self.reject("list", "--path", path)
            self.reject("log", f"{path}:1 — bad path")
        self.assertEqual(original.encode(), self.ledger.read_bytes())
        self.assertIn("Recorded", self.cli("log", "./display.py:1 — missing label"))
        self.assertIn(" display.py:1 — missing label", self.ledger.read_text())
        self.write_ledger(SEEDED.replace("reader.py", ".//reader.py").encode())
        item, = json.loads(self.cli("list", "--summary"))["items"]
        self.assertEqual(".//reader.py", item["path"])

    def test_matching_a_held_record_uses_git_case_policy_for_paths_only(self):
        held = SEEDED.splitlines()[2].replace("[open]", "[deferred]")
        held = held.replace("reader.py:4", "./READER.PY:4-5") + " (hold: wait)\n"
        for mode, duplicate in (("true", True), ("false", False)):
            with self.subTest(mode=mode):
                self.git("config", "core.ignorecase", mode)
                self.write_ledger(held.encode())
                self.assertEqual(duplicate, "Already recorded" in self.cli("log", ISSUE))
                self.write_ledger((SEEDED + held).encode())
                self.assertEqual(duplicate, "ticket" not in json.loads(self.cli("review", "3")))
                self.assertIn("Recorded", self.cli("log", ISSUE.replace("three", "THREE")))
                self.assertEqual(held, self.ledger.read_text().splitlines(keepends=True)[3])

    def test_invalid_case_policy_cannot_enable_a_write_or_duplicate_work(self):
        self.git("config", "core.ignorecase", "unknown")
        self.reject("log", ISSUE)
        self.assertFalse(self.ledger.exists())
        self.write_ledger(SEEDED.encode())
        self.assertNotIn("ticket", json.loads(self.cli("review", "3")))
        self.assertEqual(SEEDED, self.ledger.read_text())

    def test_read_only_overrides_and_bad_configuration_fail_closed(self):
        self.git("config", "found-issues.readonly", "true")
        self.reject("log", ISSUE)
        self.assertIn("No open", self.cli())
        self.git("config", "found-issues.readonly", "not-a-bool")
        self.reject("log", ISSUE)
        self.git("config", "--unset", "found-issues.readonly")
        for value in ("yes", "1", "true", "on", "broken"):
            self.reject("log", ISSUE, env=dict(self.env, FOUND_ISSUES_READONLY=value))
        self.assertFalse(self.ledger.parent.exists())

    def test_sandbox_cache_diagnostic_does_not_mask_a_valid_git_answer(self):
        import shlex
        import shutil
        shim = self.base / "git"
        original = shlex.quote(shutil.which("git"))
        shim.write_text("#!/bin/sh\n"
                        "echo \"git: error: couldn't create cache file "
                        "'/var/folders/test/T/xcrun_db-9aQ32Ztw' (errno=Operation not permitted)\" >&2\n"
                        "exec " + original + " \"$@\"\n")
        shim.chmod(0o755)
        self.env["PATH"] = str(self.base) + os.pathsep + self.env["PATH"]
        self.assertIn("Recorded", self.cli("log", ISSUE))
        self.call(original, "config", "found-issues.readonly", "true").check_returncode()
        self.reject("log", "reader.py:4 — leave this alone")
        self.assertEqual(1, len(json.loads(self.cli("list", "--json"))))

    def test_config_errors_do_not_look_like_permission(self):
        import shlex
        import shutil
        original = shlex.quote(shutil.which("git"))
        shim = self.base / "git"
        self.env["PATH"] = str(self.base) + os.pathsep + self.env["PATH"]
        for result in ("echo false; exit 1", "echo garbage; exit 0", "exit 1", "exit 0",
                       "echo 'warning: cannot read config' >&2; echo false; exit 0"):
            shim.write_text("#!/bin/sh\ncase \"$*\" in *found-issues.readonly*) " + result +
                            ";; esac\nexec " + original + " \"$@\"\n")
            shim.chmod(0o755)
            self.reject("log", ISSUE)
        self.assertFalse(self.ledger.exists())

    def test_reject_ambiguous_or_untrusted_evidence_before_creating_docs(self):
        for entry in ("reader.py:4", "reader.py:0 — no", "reader.py:99 — stale", "./" * 1024 + ISSUE,
                      "missing.py:1 — no", "../project/reader.py:4 — escape",
                      "/etc/passwd:1 — absolute", "reader.py:4 — ",
                      ISSUE + "\n- [fixed] fake", ISSUE + "\x1b[2J",
                      ISSUE + " (verified: ai)", ISSUE + " (commit: 0123456)",
                      ISSUE + " (fix: small)", ISSUE + " (PR: owner/repo#1)",
                      ISSUE + " (suggested: auto)", ISSUE + " (hold: yes)"):
            with self.subTest(entry=entry):
                self.reject("log", entry)
        self.assertFalse(self.ledger.parent.exists())

    def test_spaced_unicode_name_and_nested_working_directory(self):
        sub = self.root / "src"
        sub.mkdir()
        rel = "src/réader file.py"
        (self.root / rel).write_text("first\nsecond\n")
        self.cli("log", rel + ":2 — deuxième", cwd=sub)
        result = json.loads(self.cli("list", "--summary", "--path", rel, cwd=sub))
        self.assertEqual(1, result["open"])
        self.assertEqual(rel, result["items"][0]["path"])
        self.assertTrue(self.ledger.exists())

    def test_corruption_is_readable_but_never_written_through(self):
        for bad in (b"<<<<<<< HEAD\n=======\n>>>>>>> branch\n", b"bad\xff", b"a\x00b"):
            original = SEEDED.encode() + bad
            self.write_ledger(original)
            self.reject("log", "reader.py:1 — different issue")
            self.assertEqual(original, self.ledger.read_bytes())

    def test_external_ledger_and_docs_links_never_receive_writes(self):
        other = self.base / "elsewhere"
        other.mkdir()
        self.ledger.parent.symlink_to(other)
        self.reject("log", ISSUE)
        self.assertEqual([], list(other.iterdir()))
        self.ledger.parent.unlink()
        self.ledger.parent.mkdir()
        path = other / "actual.md"
        self.ledger.symlink_to(path)
        self.reject("log", ISSUE)
        self.assertFalse(path.exists())
        path.write_text(SEEDED)
        self.reject("log", ISSUE)
        self.reject("list", "--summary")
        self.assertEqual(SEEDED, path.read_text())

    def test_concurrent_duplicate_and_distinct_writers(self):
        def record(n):
            return self.cli("log", f"reader.py:4 — unique symptom {n % 13}")
        with concurrent.futures.ThreadPoolExecutor(6) as pool:
            results = list(pool.map(record, range(39)))
        self.assertEqual(13, sum("Already recorded" not in r for r in results))
        rows = json.loads(self.cli("list", "--json"))
        self.assertEqual(13, len(rows))
        self.assertEqual({f"unique symptom {n}" for n in range(13)}, {r["symptom"] for r in rows})
        self.assertEqual([self.ledger], list(self.ledger.parent.iterdir()))

    def test_summary_uses_exact_path_and_human_output_remains_bounded(self):
        self.write_ledger((SEEDED + SIBLINGS).encode())
        out = self.cli("list", "--path", "reader.py")
        self.assertIn("reader.py:4", out)
        self.assertNotIn("backup-only", out)
        self.assertIn("96 more", self.cli())
        self.assertEqual(101, len(json.loads(self.cli("list", "--json"))))
        self.reject("list", "--json", "--path", "reader.py")
        self.reject("list", "--summary", "--path", "../reader.py")

    def test_legacy_label_is_for_display_only(self):
        data = ("- [open] 2026-12-21 reader.py:read-lines — lost rows\n"
                "- [open] 2026-12-21 — missing location\n").encode()
        self.write_ledger(data)
        listing = self.cli()
        self.assertIn("#1 reader.py:read-lines — lost rows", listing)
        self.assertIn("#2 Project — missing location", listing)
        self.assertIn("No open issues", self.cli("list", "--path", "reader.py"))
        for number in ("1", "next"):
            result = json.loads(self.cli("review", number))
            self.assertEqual("blocked", result["status"])
            self.assertNotIn("ticket", result)
        self.assertEqual(data, self.ledger.read_bytes())

    def test_more_is_another_bounded_page_including_for_a_single_path(self):
        rows = [f"- [open] 2026-12-21 reader.py:4 — issue {n}" for n in range(13)]
        rows[0] += " (manual: needs hardware)"
        rows[5] = rows[5].replace("[open]", "[open] [!]")
        rows[8] += " (PR: a/b#9)"
        self.write_ledger(("\n".join(rows) + "\n" + SIBLINGS).encode())
        seen = []
        for page, remaining in ((1, 8), (2, 3), (3, 0)):
            args = ("list", "--path", "reader.py", "--page", str(page))
            view = json.loads(self.cli(*args, "--summary"))
            self.assertEqual(13, view["open"])
            self.assertLessEqual(len(view["items"]), 5)
            self.assertEqual(remaining, view["omitted"])
            seen.extend(r["line_no"] for r in view["items"])
            if remaining:
                self.assertIn(f"--page {page + 1}", self.cli(*args))
        self.assertEqual([6, 2, 3, 4, 5, 7, 8, 10, 11, 12, 13, 1, 9], seen)
        self.reject("list", "--summary", "--path", "reader.py", "--page", "4")

    def test_dense_list_keeps_priorities_and_counts_across_distant_pages(self):
        data = ("- [open] 2026-12-21 reader.py:4 — same\n" * 25001
                + "- [open] [!] 2026-12-21 reader.py:1 — urgent\n"
                + "- [open] [!] 2026-12-21 reader.py:2 — held (manual: device)\n"
                + "- [unknown] other\n")
        self.write_ledger(data.encode())
        for page, lines in [(1, [25002, 1, 2, 3, 4]), (5001, [25000, 25001, 25003])]:
            result = json.loads(self.cli("list", "--summary", "--page", str(page)))
            self.assertEqual(25003, result["open"])
            self.assertEqual(1, result["warnings"]["unknown_statuses"])
            self.assertEqual(lines, [r["line_no"] for r in result["items"]])
        self.assertEqual("[]\n", self.cli("list", "--json", "--status=fixed"))

    def test_invalid_flags_never_trigger_an_unbounded_dump_or_wrong_file(self):
        for args in (("--json", "--page", "1"), ("--page", "0"), ("--page", "-1"),
                     ("--page", "18446744073709551615"), ("--page", "a"),
                     ("--page", "1", "--page", "2"), ("--path", "--json"),
                     ("--summary", "--summary"), ("--json", "--json")):
            self.reject("list", *args)

    def test_nested_repository_never_writes_parent_or_inherited_checkout(self):
        self.write_ledger(SEEDED.encode())
        child = self.root / "nested"
        seed(child, "capture")
        self.git("init", "-q", cwd=child)
        self.env.update(CLAUDE_PROJECT_DIR=str(self.root))
        self.assertIn("No open", self.cli(cwd=child))
        self.cli("log", ISSUE, cwd=child)
        self.assertTrue((child / "docs/found-issues.md").exists())
        self.assertEqual(SEEDED, self.ledger.read_text())

    def test_normal_work_cannot_grant_automation(self):
        self.git("config", "found-issues.autofix", "true")
        original = (self.root / ".git/config").read_bytes()
        self.assertIn("paused", self.cli())
        self.cli("log", ISSUE)
        self.assertIn("paused", self.cli())
        self.reject("autofix", "on")
        self.reject("merge")
        self.assertEqual(original, (self.root / ".git/config").read_bytes())
        self.assertFalse((self.base / ".cache/found-issues/autofix").exists())

    def test_plain_folder_is_readable_but_does_not_accept_guessed_writes(self):
        unversioned = self.base / "unversioned"
        seed(unversioned, "capture")
        self.assertIn("No open", self.cli(cwd=unversioned))
        self.reject("log", ISSUE, cwd=unversioned)
        self.assertFalse((unversioned / "docs").exists())
