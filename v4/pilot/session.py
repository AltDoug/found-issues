"""One private, tool-free model conversation over line-delimited JSON on standard streams."""
import os
import select
import signal
import subprocess
import time

from .process import NotLaunched, check_stop, decode, encode

LIMIT = 2**20


class Rejected(ValueError):
    """Keep known usage even when the model output cannot be accepted."""
    def __init__(self, usage):
        super().__init__("unexpected turn count, tool use or incomplete model response")
        self.usage = usage


def tokens(value):
    if type(value) is not int or value < 0:
        raise ValueError("unknown model usage")
    return value


class Lines:
    """A child process with its own group, a deadline and bounded output. Never echo its text."""
    def __init__(self, args, *, cwd, env, stop=None, seconds=18, label="model call"):
        self.stop, self.label = stop, label
        self.buffer, self.received = bytearray(), 0
        self.renew(seconds)
        check_stop(stop, before_launch=True)
        try:
            self.proc = subprocess.Popen(args, cwd=cwd, env=env, stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                         bufsize=0, start_new_session=True)
        except (OSError, ValueError):
            raise NotLaunched(f"{label} could not start") from None

        os.set_blocking(self.proc.stdin.fileno(), False)

    def renew(self, seconds):
        """Each request gets its own deadline and output limit."""
        self.deadline, self.received = time.monotonic() + seconds, 0

    def wait(self, writing=False):
        """Read what is available. Return whether the child can accept input."""
        check_stop(self.stop)
        remaining = self.deadline - time.monotonic()
        if remaining <= 0:
            raise ValueError(f"{self.label} exceeded its deadline")
        readable, writable, _ = select.select([self.proc.stdout], [self.proc.stdin] if writing else [], [],
                                              min(remaining, 0.2))
        if readable:
            data = os.read(self.proc.stdout.fileno(), 65536)
            self.received += len(data)
            if not data or self.received > LIMIT:
                raise ValueError(f"{self.label} ended early or exceeded its output limit")
            self.buffer.extend(data)
        return bool(writable)

    def send(self, message):
        # Keep reading while writing. Both pipes can fill up at once.
        data = memoryview(encode(message) + b"\n")
        while data:
            if self.wait(writing=True):
                try:
                    data = data[os.write(self.proc.stdin.fileno(), data):]
                except BlockingIOError:
                    continue
                except OSError:
                    raise ValueError(f"{self.label} ended early") from None

    def receive(self):
        while b"\n" not in self.buffer:
            self.wait()
        end = self.buffer.index(b"\n") + 1
        line = bytes(self.buffer[:end])
        del self.buffer[:end]
        event = decode(line)
        if not isinstance(event, dict):
            raise ValueError(f"unexpected {self.label} output")
        return event

    def close(self):
        # A launcher can exit before its helpers. End the private group.
        # macOS reports an exited but unreaped leader as a permission error.
        self.proc.poll()
        try:
            os.killpg(self.proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        self.proc.wait(timeout=5)
        self.proc.stdin.close()
        self.proc.stdout.close()


class Rpc(Lines):
    """The Codex app server. A request before a turn starts never reaches a model."""
    count = 0

    def request(self, method, params):
        self.count += 1
        self.send(dict(id=self.count, method=method, params=params))
        return self.count

    def call(self, method, params):
        self.request(method, params)
        for _ in range(200):
            event = self.receive()
            if event.get("id") == self.count and "method" not in event:
                if "result" not in event:
                    raise ValueError(f"{self.label} refused {method}")
                return event["result"]
        raise ValueError(f"unexpected {self.label} output")

    def initialize(self):
        # Streamed fragments repeat the final message and can exhaust the output limit.
        quiet = [f"item/{x}" for x in ("agentMessage/delta", "reasoning/textDelta", "reasoning/summaryTextDelta")]
        self.call("initialize", dict(clientInfo=dict(name="found_issues_pilot", version="1"),
                                     capabilities=dict(experimentalApi=True, optOutNotificationMethods=quiet)))
        self.send(dict(method="initialized", params={}))

    def config(self):
        """Refuse a profile that sends the built-in provider's requests somewhere else."""
        config = self.call("config/read", {"includeLayers": False})["config"]
        if (config.get("openai_base_url") or config.get("model_provider") not in (None, "openai")
                or "openai" in (config.get("model_providers") or {})
                or config.get("chatgpt_base_url") not in (None, "https://chatgpt.com/backend-api/")):
            raise ValueError("the Codex profile overrides the OpenAI provider")
        return config


def answer(**fields):
    """A JSON schema for one flat object with only these fields."""
    return dict(type="object", properties=fields, required=list(fields), additionalProperties=False)


TEXT = dict(type="string")
EDIT = answer(old=TEXT, new=TEXT)
VERDICT = answer(verdict=dict(type="string", enum=["accept", "reject"]), input=TEXT, why=TEXT)


class Codex:
    """An isolated thread has no inherited instructions, skills, MCP servers or tools."""
    def __init__(self, args, spec, instructions, schema=EDIT, **limits):
        self.spec, self.schema, self.total = spec, schema, [0, 0, 0]
        self.lines = Rpc(args, **limits)
        try:
            self.start(instructions, limits["cwd"])
        except ValueError as exc:
            self.lines.close()
            # No turn was requested, so nothing was sent to a model.
            raise NotLaunched(str(exc)) from None
        except BaseException:
            self.lines.close()
            raise

    def start(self, instructions, cwd):
        self.lines.initialize()
        self.lines.config()
        reply = self.lines.call("thread/start", dict(
            isolatedDynamicTools=True, ephemeral=True, environments=[], dynamicTools=[],
            baseInstructions=instructions, developerInstructions="Reply with the JSON object only.",
            model=self.spec["model"], approvalPolicy="never", sandbox="read-only", cwd=str(cwd)))
        # An older server can ignore the request and load a full profile.
        if (reply.get("isolatedDynamicTools") is not True or reply.get("instructionSources") != []
                or reply.get("model") != self.spec["model"] or reply.get("modelProvider") != "openai"):
            raise ValueError("this Codex version cannot isolate the request, update it")
        self.thread = reply["thread"]["id"]

    def usage(self, meter):
        cached = tokens(meter["cachedInputTokens"])
        total = [tokens(tokens(meter["inputTokens"]) - cached), cached, tokens(meter["outputTokens"])]
        used = [tokens(a - b) for a, b in zip(total, self.total)]
        self.total = total
        return used

    def ask(self, message):
        request = self.lines.request("turn/start", dict(
            threadId=self.thread, input=[dict(type="text", text=message)],
            effort=self.spec["effort"], outputSchema=self.schema))
        texts, meter, clean = [], None, True
        while True:
            event = self.lines.receive()
            method, params = event.get("method"), event.get("params") or {}
            if method is None:
                if event.get("id") == request and "result" not in event:
                    raise ValueError("model call was refused")
            elif "id" in event or method == "error":
                # A server request means a tool or an approval, never an edit.
                clean = False
                if "id" in event:
                    break
            elif method == "thread/tokenUsage/updated":
                meter = params["tokenUsage"]["total"]
            elif method == "item/completed":
                item = params["item"]
                if item["type"] == "agentMessage":
                    texts.append(item["text"])
                clean &= item["type"] in ("agentMessage", "reasoning", "userMessage")
            elif method == "turn/completed":
                clean &= params["turn"].get("status") == "completed"
                break
        usage = self.usage(meter) if meter else None
        if not clean or usage is None or len(texts) != 1 or not isinstance(texts[0], str):
            raise Rejected(usage)
        return texts[0], usage

    def close(self):
        self.lines.close()


class Claude:
    """Claude Code with a replaced system prompt, no tools and no saved session."""
    def __init__(self, args, spec, instructions, schema=EDIT, **limits):
        # The instructions describe the fields. The caller checks them.
        self.lines = Lines([*args, "--system-prompt", instructions], **limits)

    def ask(self, message):
        self.lines.send(dict(type="user", message=dict(role="user", content=[dict(type="text", text=message)])))
        started = False
        while True:
            event = self.lines.receive()
            if event.get("type") == "system" and event.get("subtype") == "init":
                started = True
                if event.get("tools") != [] or event.get("mcp_servers") != []:
                    # End it before a tool can start another model request.
                    raise Rejected(None)
            elif event.get("type") == "result":
                break
        meter = event["usage"]
        usage = [tokens(meter["input_tokens"]) + tokens(meter.get("cache_creation_input_tokens", 0)),
                 tokens(meter["cache_read_input_tokens"]), tokens(meter["output_tokens"])]
        if (not started or type(event.get("num_turns")) is not int or event["num_turns"] != 1
                or event.get("is_error") or event.get("permission_denials")
                or any((meter.get("server_tool_use") or {}).values())
                or not isinstance(event.get("result"), str)):
            raise Rejected(usage)
        return event["result"], usage

    def close(self):
        self.lines.close()
