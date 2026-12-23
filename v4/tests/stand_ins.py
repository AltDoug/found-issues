"""Stand-in Codex, Claude Code and GitHub CLIs. They replay prepared answers and keep what they got."""
import json
from pathlib import Path
import sys

COMMON = '''#!{python}
import json, os, subprocess, sys
from pathlib import Path
HERE = Path(__file__).resolve().parent
def out(**event): print(json.dumps(event), flush=True)
def note(name, value):
    with open(HERE / f"{{name}}.jsonl", "a") as f: f.write(json.dumps(value) + "\\n")
def role(rules):
    return next(k for k, v in dict(tests="You write tests", fix="You repair", review="You are the last").items()
                if rules.startswith(v))
def answer(who, message):
    note(who, message)
    path = HERE / "answers.json"
    answers = json.loads(path.read_text())
    left = answers.get(who) or [{{}}]
    value = left.pop(0)
    path.write_text(json.dumps(dict(answers, **{{who: left}})))
    if isinstance(value, dict) and "git" in value:  # Something changes in the checkout meanwhile.
        subprocess.run(["git", "-C", answers["checkout"], *value["git"]], check=True)
        value = value.get("answer", {{}})
    if value == "kill":
        os.kill(os.getppid(), 9)
    return value if isinstance(value, str) else json.dumps(value)
'''
CODEX = COMMON + '''
note("codex", sys.argv[1:])
who, total = None, [0, 0]
for line in sys.stdin:
    msg = json.loads(line)
    method, n, params = msg["method"], msg.get("id"), msg.get("params", {{}})
    if method == "config/read":
        out(id=n, result=dict(config=dict(cli_auth_credentials_store="keyring", model_provider=None)))
    elif method == "account/read":
        out(id=n, result=dict(account=dict(type=os.environ.get("X") or "chatgpt", email="a@example.org")))
    elif method == "account/rateLimits/read":
        out(id=n, result=dict(rateLimits=dict(primary=dict(usedPercent=12))))
    elif method == "thread/start":
        who = role(params["baseInstructions"])
        note("threads", params)
        out(id=n, result=dict(isolatedDynamicTools=True, instructionSources=[], model=params["model"],
                              modelProvider="openai", thread=dict(id="t")))
    elif method == "turn/start":
        text = answer(who, params["input"][0]["text"])
        out(id=n, result=dict(turn={{}}))
        out(method="error", params=dict(willRetry=True))
        if text == "tool":
            out(method="item/completed", params=dict(item=dict(type="commandExecution")))
        out(method="item/completed", params=dict(item=dict(type="agentMessage", text=text)))
        total = [total[0] + 100, total[1] + 10]
        out(method="thread/tokenUsage/updated", params=dict(tokenUsage=dict(total=dict(
            inputTokens=total[0], cachedInputTokens=0, outputTokens=total[1]))))
        out(method="turn/completed", params=dict(turn=dict(status="completed")))
    elif n is not None:
        out(id=n, result={{}})
'''
CLAUDE = COMMON + '''
if sys.argv[1:3] == ["auth", "status"]:
    out(loggedIn=True, apiProvider="firstParty", authMethod="claude.ai", subscriptionType="max")
    sys.exit()
who = role(sys.argv[sys.argv.index("--system-prompt") + 1])
note("models", [who, sys.argv[sys.argv.index("--model") + 1]])
for line in sys.stdin:
    text = answer(who, json.loads(line)["message"]["content"][0]["text"])
    out(type="system", subtype="init", tools=[], mcp_servers=[])
    out(type="result", num_turns=1, result=text, is_error=False, permission_denials=[],
        usage=dict(input_tokens=100, cache_creation_input_tokens=0, cache_read_input_tokens=0, output_tokens=10))
'''
GH = COMMON + '''
note("gh", sys.argv[1:])
if sys.argv[1:3] == ["pr", "create"] and os.environ.get("GH_FAILS"):
    sys.exit("no permission")
if sys.argv[1:3] == ["pr", "create"]:
    note("body", Path(sys.argv[sys.argv.index("--body-file") + 1]).read_text())
    print("https://github.com/example/project/pull/7")
'''


def install(folder: Path):
    folder.mkdir()
    for name, body in (("codex", CODEX), ("claude", CLAUDE), ("gh", GH)):
        path = folder / name
        path.write_text(body.format(python=sys.executable))
        path.chmod(0o755)


class Record:
    """What the stand-ins were asked."""
    def __init__(self, folder: Path):
        self.folder = folder

    def prepare(self, **answers):
        (self.folder / "answers.json").write_text(json.dumps(answers))

    def __getitem__(self, name):
        path = self.folder / f"{name}.jsonl"
        return [json.loads(x) for x in path.read_text().splitlines()] if path.exists() else []
