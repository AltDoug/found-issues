"""Isolated conversations with stand-in hosts, relevant excerpts and captured test output. No models."""
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pilot import context, inside, models, process, sandbox, session

CODEX = '''import json, sys, time
mode = sys.argv[1]
def out(**event): print(json.dumps(event), flush=True)
turns = 0
for line in sys.stdin:
    msg = json.loads(line)
    method, n = msg["method"], msg.get("id")
    if method == "initialize":
        open("init.json", "w").write(line)
        out(id=n, result={})
    elif method == "config/read":
        extra = dict(url=dict(openai_base_url="https://example.invalid"),
                     named=dict(model_providers=dict(openai=dict(base_url="https://example.invalid"))),
                     chat=dict(chatgpt_base_url="https://example.invalid")).get(mode, {})
        out(id=n, result=dict(config=dict(dict(chatgpt_base_url="https://chatgpt.com/backend-api/",
                                               model_provider=None), **extra)))
    elif method == "thread/start":
        open("start.json", "w").write(line)
        reply = dict(isolatedDynamicTools=mode != "old", instructionSources=["AGENTS.md"] if mode == "profile" else [],
                     model="chosen", modelProvider="proxy" if mode == "proxy" else "openai", thread=dict(id="t"))
        if mode == "old": del reply["isolatedDynamicTools"]
        out(id=n, result=reply)
    elif method == "turn/start":
        turns += 1
        open("turn.json", "w").write(line)
        out(id=n, result=dict(turn={}))
        if mode == "silent": time.sleep(30)
        if mode == "loud": out(method="item/started", params=dict(text="x"*700000))
        if mode == "die": sys.exit(0)
        if mode == "tool": out(method="item/completed", params=dict(item=dict(type="commandExecution")))
        if mode == "approval": out(id=9, method="item/commandExecution/requestApproval", params={})
        out(method="item/completed", params=dict(item=dict(type="reasoning")))
        out(method="item/completed", params=dict(item=dict(type="agentMessage", text=f"answer {turns}")))
        out(method="thread/tokenUsage/updated", params=dict(tokenUsage=dict(total=dict(
            inputTokens=95*turns, cachedInputTokens=55*(turns-1), outputTokens=7*turns))))
        out(method="turn/completed", params=dict(turn=dict(status="failed" if mode == "failed" else "completed")))
'''
CLAUDE = '''import json, sys
mode = sys.argv[1]
def out(**event): print(json.dumps(event), flush=True)
for line in sys.stdin:
    out(type="system", subtype="init", tools=["Bash"] if mode == "tool" else [], mcp_servers=[])
    if mode == "tool":
        import time; time.sleep(30)
    out(type="result", num_turns=2 if mode == "turns" else 1, result="{}", is_error=False, permission_denials=[],
        usage=dict(input_tokens=30, cache_creation_input_tokens=10, cache_read_input_tokens=55,
                   output_tokens=0.5 if mode == "meter" else 7,
                   server_tool_use=dict(web_search_requests=int(mode == "search"))))
'''


class Conversations(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.spec = dict(model="chosen", effort="medium")

    def open(self, kind, script, mode, **options):
        host = kind([sys.executable, "-IB", "-c", script, mode], self.spec, "rules",
                    **dict(dict(cwd=self.root, env={}, seconds=5), **options))
        self.addCleanup(host.close)
        return host

    def test_codex_isolates_and_counts_each_request_once(self):
        host = self.open(session.Codex, CODEX, "good")
        self.assertEqual(("answer 1", [95, 0, 7]), host.ask("fix"))
        self.assertEqual(("answer 2", [40, 55, 7]), host.ask("again"))
        sent = json.loads((self.root / "start.json").read_text())["params"]
        self.assertEqual((True, True, [], [], "rules"), tuple(sent[k] for k in (
            "isolatedDynamicTools", "ephemeral", "environments", "dynamicTools", "baseInstructions")))

    def test_a_reviewer_uses_its_own_model_rules_and_answer_shape(self):
        opened = []
        with patch.dict(models.HOSTS, claude=lambda args, spec, rules, schema, **_: opened.append(
                (args[args.index("--model") + 1], rules, schema)) or self.open(session.Codex, CODEX, "good")):
            spec = dict(self.spec, provider="claude", reviewer="critic", host=dict(path="/x", store="claude.ai"),
                        scratch=str(self.root), stop_file=None, timeout_seconds=5)
            with models.reviewing(spec) as ask:
                ask("review")
        self.assertEqual([("critic", models.REVIEW, session.VERDICT)], opened)
        self.open(session.Codex, CODEX, "good", schema=session.VERDICT).ask("review")
        self.assertEqual(session.VERDICT, json.loads((self.root / "turn.json").read_text())["params"]["outputSchema"])

    def test_codex_without_confirmed_isolation_never_gets_the_prompt(self):
        for mode in ("old", "profile", "proxy", "url", "named", "chat"):
            with self.subTest(mode=mode), self.assertRaises(process.NotLaunched):
                self.open(session.Codex, CODEX, mode)

    def test_codex_tools_failures_and_lost_replies_are_not_answers(self):
        for mode in ("tool", "failed"):
            with self.subTest(mode=mode), self.assertRaises(session.Rejected) as caught:
                self.open(session.Codex, CODEX, mode).ask("fix")
            self.assertEqual([95, 0, 7], caught.exception.usage)
        with self.assertRaises(session.Rejected) as caught:
            self.open(session.Codex, CODEX, "approval").ask("fix")
        self.assertIsNone(caught.exception.usage)
        with self.assertRaisesRegex(ValueError, "ended early") as caught:
            self.open(session.Codex, CODEX, "die").ask("fix")
        self.assertNotIsInstance(caught.exception, process.NotLaunched)

    def test_a_stop_or_deadline_ends_a_waiting_request(self):
        stop = self.root / "STOP"
        host = self.open(session.Codex, CODEX, "silent", stop=stop)
        stop.touch()
        with self.assertRaisesRegex(ValueError, "stopped"):
            host.ask("fix")
        stop.unlink()
        host = self.open(session.Codex, CODEX, "silent")
        host.lines.renew(0.3)
        with self.assertRaisesRegex(ValueError, "deadline"):
            host.ask("fix")

    def test_output_limit_applies_to_each_request_and_fragments_are_declined(self):
        host = self.open(session.Codex, CODEX, "loud")
        for n in (1, 2, 3):
            host.lines.renew(5)
            self.assertEqual(f"answer {n}", host.ask("fix")[0])
        quiet = json.loads((self.root / "init.json").read_text())["params"]["capabilities"]
        self.assertIn("item/agentMessage/delta", quiet["optOutNotificationMethods"])

    def test_a_large_prompt_cannot_deadlock_or_outlive_the_deadline(self):
        chatty = "import sys\nprint('{\"a\": \"' + 'x'*300000 + '\"}', flush=True)\n"
        for script, error in ((chatty + "sys.stdin.readline(); print('{}', flush=True)", None),
                              ("import time; time.sleep(30)", "deadline")):
            lines = session.Lines([sys.executable, "-IB", "-c", script], cwd=self.root, env={}, seconds=5)
            self.addCleanup(lines.close)
            if error:
                lines.renew(0.5)
                with self.assertRaisesRegex(ValueError, error):
                    lines.send("y" * 400000)
            else:
                lines.send("y" * 400000)
                self.assertEqual(["a"], list(lines.receive()))
                self.assertEqual({}, lines.receive())

    def test_claude_usage_and_limits(self):
        self.assertEqual(("{}", [40, 55, 7]), self.open(session.Claude, CLAUDE, "good").ask("fix"))
        with self.assertRaises(session.Rejected) as caught:
            self.open(session.Claude, CLAUDE, "tool").ask("fix")
        self.assertIsNone(caught.exception.usage)
        for mode in ("turns", "search"):
            with self.subTest(mode=mode), self.assertRaises(session.Rejected) as caught:
                self.open(session.Claude, CLAUDE, mode).ask("fix")
            self.assertEqual([40, 55, 7], caught.exception.usage)
        with self.assertRaisesRegex(ValueError, "usage"):
            self.open(session.Claude, CLAUDE, "meter").ask("fix")

    def test_conversation_starts_late_and_always_closes(self):
        cli = self.root / "claude"
        cli.write_text(f"#!{sys.executable}\nimport sys\nsys.argv[1] = 'good'\n" + CLAUDE)
        cli.chmod(0o700)
        spec = dict(self.spec, provider="claude", host=dict(path=str(cli), store="claude.ai"),
                    scratch=str(self.root), stop_file=str(self.root / "STOP"), timeout_seconds=5)
        with models.conversation(spec) as ask:
            self.assertEqual(("{}", [40, 55, 7]), ask("one"))
            self.assertEqual(("{}", [40, 55, 7]), ask("two"))
        spec["host"]["path"] = str(self.root / "absent")
        with self.assertRaises(process.NotLaunched), models.conversation(spec) as ask:
            ask("one")
        self.assertEqual([cli], list(self.root.iterdir()))


class Excerpts(unittest.TestCase):
    def test_small_files_are_complete_and_a_radius_is_a_hard_limit(self):
        source = "a = 1\nb = 2\nc = 3\n"
        self.assertEqual([(1, source)], context.excerpts(source, 2))
        self.assertEqual([(2, "b = 2\n")], context.excerpts(source, 2, radius=0))

    def test_large_files_keep_the_function_and_the_helpers_it_uses(self):
        noise = "".join(f"unused_{i}() {{\n  echo {'x' * 60}\n}}\n\n" for i in range(400))
        helper = "# Reject an empty value.\nneed_value() {\n  [[ -n \"$1\" ]]\n}\n\n"
        target = "parse() {\n  need_value \"$1\" || return 2\n  value=\"$1\"\n}\n\n"
        source = helper + noise + target + noise
        line = source[:source.index('  value="$1"')].count("\n") + 1
        parts = context.excerpts(source, line)
        text = "".join(t for _, t in parts)
        self.assertIn(helper, text)
        self.assertIn(target, text)
        self.assertLessEqual(len(text.encode()), context.BUDGET)
        lines = source.splitlines(True)
        for start, part in parts:
            self.assertEqual(part, "".join(lines[start-1:start-1+part.count("\n")]))

    def test_a_long_function_keeps_its_name_and_the_cited_line(self):
        source = "def long():\n" + "".join(f"    step_{i} = {'y' * 50}\n" for i in range(1500))
        parts = context.excerpts(source, 900)
        self.assertEqual(1, parts[0][0])
        self.assertIn("step_898 = ", "".join(t for _, t in parts))
        self.assertLessEqual(sum(len(t) for _, t in parts), context.BUDGET)

    def test_a_huge_function_header_stays_within_the_budget(self):
        source = "def long(" + "a" * 18000 + "):\n" + "".join(f"    step_{i} = {'y' * 50}\n" for i in range(900))
        self.assertLessEqual(sum(len(t) for _, t in context.excerpts(source, 700)), context.BUDGET)

    def test_an_oversized_line_is_refused(self):
        with self.assertRaisesRegex(ValueError, "too long"):
            context.excerpts("x" * 20000 + "\n", 1)

    def test_output_is_bounded_on_both_ends(self):
        text = models.bounded("START" + "é" * 4000 + "END")
        self.assertLessEqual(len(text.encode()), models.OUTPUT_LIMIT + 20)
        self.assertTrue(text.startswith("START") and text.endswith("END"))


class Observed(unittest.TestCase):
    BODY = ("import unittest\nfrom pathlib import Path\nclass T(unittest.TestCase):\n"
            "    def test_ok(self): pass\n"
            "    def test_value(self): self.assertEqual(Path('value.txt').read_text(), 'good')\n")
    SUITE = [sys.executable, "-B", "-m", "unittest", "-v"]

    def check(self, suite, name, body, edit=None):
        with tempfile.TemporaryDirectory() as folder:
            spec = dict(issue=dict(path="value.txt"), test=name, source_executable=False)
            files = {"value.txt": "bad", name: body}
            return inside.observe(Path(folder) / "visible", spec, files, suite, edit)

    def test_unittest_failure_is_reported_without_the_project_path(self):
        text = self.check(self.SUITE, "test_value.py", self.BODY)
        self.assertIn("'bad' != 'good'", text)
        self.assertNotIn("test_ok", text)
        self.assertNotIn(tempfile.gettempdir(), text)
        self.assertIn("'worse' != 'good'", self.check(self.SUITE, "test_value.py", self.BODY,
                                                      dict(old="bad", new="worse")))
        self.assertIsNone(self.check(self.SUITE, "test_value.py", self.BODY, dict(old="bad", new="good")))

    def test_output_comes_from_a_container_without_the_guard_or_ledger(self):
        spec = dict(issue=dict(path="value.txt", symptom="ledger-sentinel"), test="test_value.py",
                    guard="extra.py", source_executable=False)
        files = {"value.txt": "bad", "test_value.py": self.BODY, "extra.py": "guard-sentinel",
                 "docs/found-issues.md": "ledger-sentinel"}
        with patch.object(sandbox, "launch", return_value=dict(output="text")) as launch:
            self.assertEqual("text", sandbox.observe(spec, files, None))
        payload = launch.call_args.args[1]
        self.assertNotIn("sentinel", json.dumps(payload))
        self.assertNotIn("extra.py", json.dumps(payload))
        with self.assertRaisesRegex(ValueError, "only"):
            inside.observe(Path("unused"), spec, files, self.SUITE, None)

    def test_hanging_or_endless_tests_are_bounded(self):
        with tempfile.TemporaryDirectory() as folder:
            run = [sys.executable, "-IB", "-c"]
            code, text = inside.capture([*run, "import time; time.sleep(30)"], folder, seconds=1)
            self.assertIsNone(code)
            self.assertIn("did not finish", text)
            code, text = inside.capture([*run, "while True: print('x' * 100000)"], folder, seconds=10)
            self.assertIsNone(code)
            self.assertIn("512 KiB", text)
            self.assertEqual((3, b"ok\n"), inside.capture([*run, "print('ok'); raise SystemExit(3)"], folder))

    @unittest.skipUnless(shutil.which("bats"), "Bats runner unavailable")
    def test_bats_output_keeps_only_failed_cases(self):
        body = '@test "fine" {\n  true\n}\n@test "value" {\n  [ "$(cat value.txt)" = good ]\n}\n'
        text = self.check(["bats", "--tap"], "value.bats", body)
        self.assertIn("not ok 2 value", text)
        self.assertNotIn("fine", text)


if __name__ == "__main__":
    unittest.main()
