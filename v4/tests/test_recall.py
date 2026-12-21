"""Check the packaged hook with 100 real paths and their 100 near misses per host.

These are routing checks with known issues, not a measure of model accuracy.
"""
import hashlib
import json
from pathlib import Path
import sys

from test_tracking import BIN, Checkout

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from package import HOSTS, stage


def event(host, root, rel):
    path = str(root / rel)
    if host == "agy":
        return dict(hookEventName="PostToolUse", conversationId=host, cwd=str(root),
                    toolCall={"name": "read_file", "args": {"Path": json.dumps(path)}})
    common = dict(hook_event_name="PostToolUse", session_id=host, cwd=str(root))
    if host == "codex":
        cmd = f"*** Begin Patch\n*** Update File: {rel}\n@@\n-x\n+y\n*** End Patch"
        return dict(common, tool_name="apply_patch", tool_input={"command": cmd},
                    tool_response="Exit code: 0\nDone")
    return dict(common, tool_name="Read", tool_input={"file_path": path})


class Routing(Checkout):
    def notice(self, host, rel):
        def hook(info):
            result = self.call(self.exe, "hook", stdin=json.dumps(info).encode())
            self.assertEqual((0, b""), (result.returncode, result.stderr))
            return result.stdout
        info = event(host, self.root, rel)
        data = hook(info)
        if host == "agy":
            self.assertFalse(data)
            data = hook(dict(hookEventName="PreInvocation", conversationId=host, cwd=str(self.root)))
        if not data:
            return None
        message = json.loads(data)
        if host == "agy":
            return message["injectSteps"][0]["systemMessage"]["systemMessage"]
        return message["hookSpecificOutput"]["additionalContext"]

    def test_case_aliases_follow_git_policy_across_lookup_and_reminders(self):
        self.exe = BIN
        old = "".join(f"- [open] 2026-12-21 ./READER.PY:4 — case {i}\n" for i in range(7))
        self.write_ledger(old.encode())
        for mode in ("false", "true"):
            self.git("config", "core.ignorecase", mode)
            for host in HOSTS:
                with self.subTest(host=host, mode=mode):
                    message = self.notice(host, "reader.py")
                    if mode == "true":
                        self.assertIn("· 7 open ", message)
                    else:
                        self.assertIsNone(message)
                    self.assertIsNone(self.notice(host, "reader.py"))
            view = json.loads(self.cli("list", "--summary", "--path", "reader.py"))
            self.assertEqual(7 if mode == "true" else 0, view["open"])
        second = json.loads(self.cli("list", "--summary", "--path", "reader.py", "--page", "2"))
        self.assertEqual([6, 7], [row["line_no"] for row in second["items"]])
        self.assertEqual("./READER.PY", json.loads(self.cli("list", "--json"))[0]["path"])
        self.assertEqual(old.encode(), self.ledger.read_bytes())

    def test_exact_matches_and_unrelated_names_do_not_invoke_git(self):
        self.exe = BIN
        self.write_ledger(b"- [open] 2026-12-21 reader.py:4 \xe2\x80\x94 sample\n")
        shim = self.base / "git"
        marker = self.base / "invoked"
        shim.write_text('#!/bin/sh\n: > "$HOME/invoked"\nexit 1\n')
        shim.chmod(0o700)
        self.env["PATH"] = str(self.base)
        for name, count in (("display.py", 0), ("reader.py", 1)):
            self.assertEqual(count, json.loads(self.cli("list", "--summary", "--path", name))["open"])
            self.assertEqual(bool(count), bool(self.notice("claude", name)))
        self.assertFalse(marker.exists())

    def test_case_aliases_share_one_reminder_even_with_mixed_ledger_spelling(self):
        self.exe = BIN
        self.git("config", "core.ignorecase", "true")
        # On Linux both names can survive canonicalization. Never modify
        # the original file on a case-insensitive volume.
        if not (self.root / "READER.PY").exists():
            (self.root / "READER.PY").write_text("second spelling\n")
        data = ("- [open] 2026-12-21 reader.py:1 — first\n"
                "- [open] 2026-12-21 READER.PY:2 — second\n")
        self.write_ledger(data.encode())
        for host in HOSTS:
            self.assertIn("· 2 open ", self.notice(host, "READER.PY"))
            self.assertIsNone(self.notice(host, "reader.py"))

    def test_non_ascii_legacy_names_are_kept_in_case_alias_lookup(self):
        self.exe = BIN
        self.git("config", "core.ignorecase", "true")
        for opened, old in (("k.py", "K.PY"), ("λ.py", "Λ.PY")):
            (self.root / opened).write_text("sample\n")
            self.write_ledger(f"- [open] 2026-12-21 {old}:1 — sample\n".encode())
            self.assertIn("· 1 open ", self.notice("claude", opened))
            self.assertEqual(1, json.loads(self.cli("list", "--summary", "--path", opened))["open"])

    def test_each_host_exact_hits_misses_and_replays(self):
        fixtures = []
        rows = []
        for i in range(100):
            wanted = f"code/part {i}/résumé.py"
            other = [f"{wanted}.bak", f"old/{wanted}", f"code/part {i}/résumé.pyc",
                     f"code/part {i}/copy/résumé.py"][i % 4]
            for name in (wanted, other):
                p = self.root / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text("x\n")
            count = (i % 3) + 1
            fixtures.append((wanted, other, count))
            alias = "./" * ((i // 3) % 3)
            for j in range(count):
                rows.append(f"- [open] 2026-12-21 {alias}{wanted}:1 — secret issue {i}/{j}\n")
            rows.append(f"- [fixed] 2026-12-21 {other}:1 — was fixed\n")
            rows.append(f"- [deferred] 2026-12-21 {other}:1 — deferred\n")
        before = "".join(rows).encode()
        self.write_ledger(before)
        digest = hashlib.sha256(BIN.read_bytes()).hexdigest()
        self.env["PATH"] = "/nonexistent"
        for host in HOSTS:
            with self.subTest(host=host):
                package = self.base / host
                stage(host, BIN, digest, package)
                self.exe = package / "bin/found-issues"
                for wanted, other, count in fixtures:
                    self.assertIsNone(self.notice(host, other), other)
                    message = self.notice(host, wanted)
                    self.assertIsNotNone(message, wanted)
                    self.assertIn(f"· {count} open ", message)
                    self.assertNotIn("secret", message)
                    self.assertLess(len(message.encode()), 160)
                    self.assertIsNone(self.notice(host, wanted), wanted)
                self.assertEqual(before, self.ledger.read_bytes())
