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
