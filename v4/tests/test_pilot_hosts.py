"""Provider receipts, permission limits and stop behavior without accounts."""
import json
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pilot import job, models, process, sandbox


class Hosts(unittest.TestCase):
    def test_a_failed_launcher_cannot_leave_a_helper_running(self):
        # The child will finish on its own even if process cleanup is broken.
        script = """import os, time
if os.fork():
    os._exit(3)
time.sleep(0.5)
open("orphan", "w").close()
"""
        with tempfile.TemporaryDirectory() as folder:
            with self.assertRaisesRegex(ValueError, "failed"):
                process.invoke([sys.executable, "-IB", "-c", script],
                               cwd=folder, env={}, seconds=5)
            time.sleep(0.8)
            self.assertFalse((Path(folder) / "orphan").exists())

    def test_usage_is_normalized_without_counting_cache_reads_twice(self):
        events = [
            dict(type="item.completed", item={"type": "agent_message", "text": "{}"}),
            dict(type="turn.completed", usage=dict(input_tokens=95, cached_input_tokens=55, output_tokens=7))]
        self.assertEqual(("{}", [40, 55, 7]), models.response("codex", "\n".join(map(json.dumps, events))))
        data = dict(num_turns=1, status="SUCCESS", result="{}", response="{}",
                    usage=dict(input_tokens=40, output_tokens=7, cache_read_tokens=55))
        data.update(usage=dict(input_tokens=30, output_tokens=7, cache_read_input_tokens=55,
                               cache_creation_input_tokens=10))
        self.assertEqual(("{}", [40, 55, 7]), models.response("claude", json.dumps(data)))
        for value in (-1, 0.25, True):
            data["usage"]["input_tokens"] = value
            with self.assertRaises(ValueError):
                models.response("claude", json.dumps(data))

    def test_tool_use_or_multiple_turns_is_not_a_proposal(self):
        events = [
            dict(type="item.completed", item={"type": "command_execution"}),
            dict(type="item.completed", item={"type": "agent_message", "text": "{}"}),
            dict(type="turn.completed", usage=dict(input_tokens=95, cached_input_tokens=55, output_tokens=7))]
        with self.assertRaises(models.Rejected) as err:
            models.response("codex", "\n".join(map(json.dumps, events)))
        self.assertEqual([40, 55, 7], err.exception.usage)
        data = dict(num_turns=1, status="SUCCESS", result="{}", response="{}",
                    usage=dict(input_tokens=40, output_tokens=7, cache_read_input_tokens=55,
                               server_tool_use=dict(web_search_requests=1)))
        with self.assertRaises(models.Rejected) as err:
            models.response("claude", json.dumps(data))
        self.assertEqual([40, 55, 7], err.exception.usage)
        data["usage"]["server_tool_use"]["web_search_requests"] = 0
        self.assertEqual(("{}", [40, 55, 7]), models.response("claude", json.dumps(data)))
        with self.assertRaises(models.Rejected):
            models.response("claude", json.dumps(dict(data, num_turns=2)))

    def test_exact_edit_or_abstain_only(self):
        self.assertIsNone(models.proposal("{}"))
        self.assertEqual({"old": "a", "new": "b"},
                         models.proposal('```json\n{"old":"a","new":"b"}\n```'))
        for value in ('{"old":"a","new":4}', '{"old":"a","new":"b","more":2}', 'yes',
                      '{"old":"a","new":"b","new":"c"}', '{"old":"a","new":"' + "x"*65536 + '"}'):
            with self.assertRaises(ValueError):
                models.proposal(value)

    def test_provider_limits_and_no_environment_billing_overrides(self):
        with patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sentinel", "OPENAI_API_KEY": "sentinel",
                                     "GOOGLE_API_KEY": "sentinel", "CUSTOM": "sentinel"}):
            self.assertNotIn("sentinel", models.environment(Path("/tmp")).values())
        codex = models.arguments("codex", "/tmp/client", "chosen")
        for item in ("--ignore-user-config", "--ephemeral", "read-only", "shell_tool", "hooks"):
            self.assertIn(item, codex)
        claude = models.arguments("claude", "/tmp/client", "chosen")
        self.assertEqual("", claude[claude.index("--tools")+1])
        self.assertEqual("1", claude[claude.index("--max-turns")+1])
        self.assertIn('cli_auth_credentials_store="keyring"',
                      models.arguments("codex", "/tmp/client", "chosen", "keyring"))
        with self.assertRaises(ValueError):
            models.arguments("agy", "/tmp/client", "chosen")

    def test_bounded_subprocess_stops_without_echoing_its_output(self):
        args = [sys.executable, "-IB", "-c"]
        with tempfile.TemporaryDirectory() as folder:
            p = Path(folder) / "STOP"
            with self.assertRaisesRegex(ValueError, "stopped"):
                process.invoke([*args, "import time;open('STOP','w').close();time.sleep(20)"],
                               cwd=folder, env={}, stop=p, seconds=4)
            with self.assertRaises(ValueError) as err:
                process.invoke([*args, "print('sentinel')"], cwd=folder, env={}, limit=1)
            self.assertNotIn("sentinel", str(err.exception))
            with self.assertRaises(ValueError):
                process.invoke([*args, "import time;time.sleep(0.1)"], cwd=folder, env={}, seconds=0.05)

    def test_container_never_inherits_proxy_settings_or_background_checks(self):
        import base64
        with tempfile.TemporaryDirectory() as tmp:
            script = process.digest(sandbox.SCRIPT.read_bytes())
            runtime = dict(command=["docker", "--host", "unix:///example"], script=script)
            spec = dict(image="local", linux=process.digest(b"runner"), runtime=runtime, scratch=tmp,
                        stop_file=tmp + "/STOP", test="test.py", case="case", expect="failed",
                        issue={}, tree="tree", version="version", guard="extra.py")
            data = dict(runner=base64.b64encode(b"runner").decode())
            with patch.object(sandbox, "identify", return_value=runtime), \
                    patch.object(sandbox, "invoke", return_value=b'{}') as invoke:
                sandbox.check(spec, data, None)
                command = invoke.call_args.args[0]
                config = command[command.index("--config") + 1]
                self.assertEqual(config, invoke.call_args.kwargs["env"]["HOME"])
                self.assertEqual(Path(tmp), Path(config).parent)
                for option in ("--log-driver=none", "--no-healthcheck", "--network=none",
                               "--read-only", "--pull=never", "--cap-drop=ALL"):
                    self.assertIn(option, command)
                self.assertNotIn("--volume", command)
                self.assertEqual("extra.py", json.loads(invoke.call_args.kwargs["data"])["spec"]["guard"])
                invoke.side_effect = ValueError("stopped")
                with patch.object(sandbox.subprocess, "run") as cleanup:
                    cleanup.return_value.returncode = 0
                    with self.assertRaisesRegex(ValueError, "stopped"):
                        sandbox.check(spec, data, None)
                    args = invoke.call_args.args[0]
                    self.assertEqual(["rm", "--force", args[args.index("--name")+1]], cleanup.call_args.args[0][-3:])

    def test_inconsistent_or_skipped_evidence_cannot_succeed(self):
        before = dict(total=4, failed=1, cases_id="a" * 40)
        report = dict(before=before, after=dict(total=4, failed=0, cases_id="a" * 40), guard=dict(total=1, failed=0),
                      attempts=1, status="checks_passed", verified=True)
        self.assertTrue(job.verified_cases(report, before, "extra.py"))
        for delta in (dict(guard=None), dict(guard=dict(total=0, failed=0)),
                      dict(guard=dict(total=1, failed=True)), dict(after=dict(total=3, failed=0)),
                      dict(attempts=True), dict(after=dict(total=4, failed=False, cases_id="a" * 40)),
                      dict(before=dict(before, cases_id="b" * 40)), dict(after=dict(total=4, failed=0)),
                      dict(after=dict(total=4, failed=0, cases_id="b" * 40))):
            self.assertFalse(job.verified_cases(dict(report, **delta), before, "extra.py"))

    def test_container_requires_an_explicit_local_image(self):
        with patch.object(sandbox, "invoke") as invoke:
            with self.assertRaises(ValueError):
                sandbox.identify("example:latest", Path.cwd())
            with patch.dict(os.environ, {"DOCKER_HOST": "tcp://example.invalid"}):
                with self.assertRaises(ValueError):
                    sandbox.identify("example@sha256:" + "a"*64, Path.cwd())
            invoke.assert_not_called()
