"""Only the optional human-facing view may omit details. Full JSON stays intact."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from fixtures import environment, mixed, simple, validate


@unittest.skipUnless(os.environ.get("FI_PACKAGE"), "requires the trial package")
class Summary(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "checkout"
        self.root.mkdir()
        (self.root / ".git").mkdir()
        self.ledger = self.root / ".found-issues.md"
        self.exe = Path(os.environ["FI_PACKAGE"]).resolve(strict=True)

    def call(self, *args, status=0, **extra_env):
        before = self.ledger.read_bytes() if self.ledger.exists() else None
        env = dict(environment(self.root.parent), PATH="/nonexistent", **extra_env)
        result = subprocess.run([self.exe, "list", *args], capture_output=True, cwd=self.root,
                                env=env, timeout=10)
        self.assertEqual(result.returncode, status, result.stderr)
        self.assertEqual(before, self.ledger.read_bytes() if self.ledger.exists() else None)
        if status:
            self.assertEqual(result.stdout, b"")
            self.assertTrue(result.stderr.startswith(b"found-issues list: "))
        else:
            self.assertEqual(result.stderr, b"")
            return result.stdout

    def summary(self, *args):
        raw = self.call("--summary", *args)
        self.assertLessEqual(len(raw), 4096)
        return json.loads(raw)

    def test_empty_summary_does_not_create_a_ledger(self):
        self.assertEqual(self.summary(), {"open": 0, "needs_input": 0, "omitted": 0, "items": []})

    def test_summary_uses_the_requested_checkout_even_with_a_stale_host_directory(self):
        self.ledger.write_bytes(simple(1)[0])
        other = self.root / "other checkout"
        other.mkdir()
        (other / ".git").write_text("gitdir: ../somewhere\n")
        (other / ".found-issues.md").write_bytes(simple(2)[0])
        stale = {"CLAUDE_PROJECT_DIR": str(other)}
        self.assertEqual(json.loads(self.call("--summary", **stale))["open"], 1)
        self.assertEqual(self.summary("--cwd", other)["open"], 2)
        validate(self.call("--json", **stale), simple(2)[1])

    def test_summary_refuses_a_ledger_symlink_outside_the_checkout(self):
        foreign = self.root.parent / "unrelated.md"
        data = simple(1)[0]
        foreign.write_bytes(data)
        self.ledger.symlink_to("../unrelated.md")
        self.call("--summary", status=1)
        self.assertEqual(foreign.read_bytes(), data)
        self.ledger.unlink()
        inside = self.root / "actual.md"
        inside.write_bytes(simple(2)[0])
        self.ledger.symlink_to(inside.name)
        self.assertEqual(self.summary()["open"], 2)

    def test_exact_file_with_spaces_without_a_line_number(self):
        name = "src/a test file.py"
        self.ledger.write_bytes((f"- [open] 2026-12-21 {name} — first\n"
                                 "- [open] [!] 2026-12-21 src/a — second\n").encode())
        self.assertEqual([r["path"] for r in self.summary()["items"]], ["src/a", name])
        self.assertEqual(self.summary("--path", name)["open"], 1)
        self.assertEqual(self.summary("--path", "src/a")["open"], 1)
        self.ledger.write_bytes(f"- [open] 2026-12-21 org/repo:{name} — third".encode())
        self.assertEqual(self.summary("--path", f"org/repo:{name}")["open"], 1)
        self.assertEqual(self.summary("--path", "org/repo:src/a")["open"], 0)

    def test_number_inside_a_spaced_filename_does_not_select_a_different_file(self):
        self.ledger.write_bytes(("- [open] 2026-12-21 src/a:13 file.py — other\n"
                                 "- [open] 2026-12-21 src/a:4 fn ~12-15 — here\n"
                                 "- [open] 2026-12-21 src/a fn ~16 — too").encode())
        item, = self.summary("--path", "src/a:13 file.py")["items"]
        self.assertIsNone(item["line"])
        self.assertEqual(item["symptom"], "other")
        self.assertEqual([item["symptom"] for item in self.summary("--path", "src/a")["items"]],
                         ["here", "too"])

    def test_unlocated_hold_and_decision_remain_visible(self):
        self.ledger.write_bytes(("- [open] 2026-12-21 — needs review (hold: wait)\n"
                                 "- [open] 2026-12-21 — choose (decide: which?)").encode())
        result = self.summary()
        self.assertEqual(result["needs_input"], 1)
        held, decision = result["items"]
        self.assertIsNone(held["path"])
        self.assertTrue(held["held"])
        self.assertTrue(decision["needs_input"])
        self.assertEqual(decision["symptom"], "choose")

    def test_legacy_labels_are_visible_without_guessing_a_file(self):
        labels = ["src/reader.py:lines", "org/repo:README", "topic:with:colons"]
        self.ledger.write_bytes(("".join(f"- [open] 2026-12-21 {name} — note\n" for name in labels)
                                 + "- [open] 2026-12-21 — no location\n"
                                 + "- [open] 2026-12-21 src/reader.py:4 — actual line\n").encode())
        items = self.summary()["items"]
        self.assertEqual(labels, [item.get("label") for item in items[:3]])
        self.assertTrue(all(item["path"] is None and item["line"] is None for item in items[:3]))
        self.assertNotIn("label", items[3])
        self.assertNotIn("label", items[4])
        self.assertEqual(1, self.summary("--path", "src/reader.py")["open"])
        self.assertEqual(0, self.summary("--path", "README")["open"])
        self.assertEqual(0, self.summary("--path", "org/repo")["open"])
        for row in json.loads(self.call("--json")):
            self.assertEqual(27, len(row))
            self.assertNotIn("label", row)

    def test_display_labels_are_clipped_and_do_not_include_notes_or_metadata(self):
        label = 'a:' + '"' * 93 + '💡' * 1000
        row = f"- [open] 2026-12-21 {label} — " + '"' * 180 + " (hold: wait)\n"
        self.ledger.write_bytes((row * 5).encode())
        items = self.summary()["items"]
        self.assertEqual([label[:95] + "…"] * 5, [item["label"] for item in items])
        self.ledger.write_bytes(b"- [open] 2026-12-21 note:value (hold: wait)\n")
        self.assertNotIn("label", self.summary()["items"][0])

    def test_bound_and_priority_apply_after_counting(self):
        data, _ = simple(1000)
        self.ledger.write_bytes(data + (
            "- [open] [!] 2026-12-21 a:1 — waiting (decide: ship?)\n"
            "- [open] [!] 2026-12-21 b:2 — urgent\n"
            "- [open] [!] 2026-12-21 c:3 — wait (hold: review)\n").encode())
        result = self.summary()
        self.assertEqual((result["open"], result["needs_input"], result["omitted"]),
                         (1003, 1, 998))
        self.assertEqual([item["path"] for item in result["items"]],
                         ["b", "src/p1.py", "src/p2.py", "src/p3.py", "src/p4.py"])
        self.assertIs(result["items"][0]["critical"], True)
        self.assertEqual(result["items"][0]["line_no"], 1004)

    def test_exact_file_never_includes_other_issues_or_raw_metadata(self):
        data, rows = mixed()
        self.ledger.write_bytes(data)
        selected = self.summary("--path", "src/x")
        self.assertEqual((selected["open"], selected["needs_input"]), (2, 0))
        self.assertEqual([x["line_no"] for x in selected["items"]], [13, 14])
        self.assertNotIn("raw", selected["items"][0])
        self.assertNotIn("proof missing", str(selected))
        self.assertEqual(self.summary("--path=src")["open"], 0)
        held = self.summary("--path=src/a.py")["items"][0]
        self.assertIs(held["held"], True)
        self.assertEqual((held["line"], held["line_end"]), (7, 12))
        validate(self.call("--json", "--status=all", "--path=src"), rows)

    def test_unrecognized_statuses_and_conflicts_do_not_look_like_a_clean_ledger(self):
        self.ledger.write_bytes(("- [future] 2026-12-21 a — unrecognized\n"
                                 "<<<<<<< HEAD\n- [open] 2026-12-21 b — unresolved\n").encode())
        result = self.summary()
        self.assertEqual(result["open"], 0)
        self.assertEqual(result["warnings"], {"unknown_statuses": 1, "conflicts": 1})
        self.assertNotIn("unresolved", str(result))
        validate(self.call("--json", "--status=all"), [])

    def test_unreadable_content_never_yields_a_successful_partial_list(self):
        self.ledger.write_bytes(simple(2)[0] + b"\xff")
        self.call("--summary", status=1)
        self.call("--json", status=1)

    def test_hostile_lengths_unicode_and_escapes_remain_valid_and_bounded(self):
        for char in ('"', '\\', '💡', 'é'):
            path = char * 600
            self.ledger.write_bytes((f"- [open] 2026-12-21 {path}:12 — {char * 5000}\n" * 8).encode())
            items = self.summary("--path", path)["items"]
            self.assertEqual(len(items), 5)
            for item in items:
                self.assertTrue(item["path"].endswith("…"))
                self.assertTrue(item["symptom"].endswith("…"))

    def test_ambiguous_flags_do_not_fall_back_to_the_full_list(self):
        self.ledger.write_bytes(simple(2)[0])
        for option in ("--json", "--status=all", "--path="):
            self.call("--summary", option, status=2)

    def test_hundred_paths_and_their_lookalikes(self):
        names = [f"src/é space {i // 4}/worker {i}.rs" if i % 2 else f"src/item{i}.ts"
                 for i in range(1, 101)]
        rows = [f"- [open] 2026-12-21 {p}:{i} — near {p}x (PR-auto: a/b#{i})"
                for i, p in enumerate(names, 1)]
        rows += [f"- [fixed] 2026-12-21 {p}x:1 — resolved (verified: ai)" for p in names]
        self.ledger.write_bytes("\n".join(rows).encode())
        for i, name in enumerate(names, 1):
            hit = self.summary("--path", name)
            self.assertEqual(hit["open"], 1)
            self.assertEqual([(r["path"], r["line"]) for r in hit["items"]], [(name, i)])
            self.assertEqual(self.summary("--path", name + "x")["items"], [])
