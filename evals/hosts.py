"""Start one session with the plugin and nothing else that belongs to this user."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
MODELS = {"claude": "sonnet", "codex": "gpt-6.2-sol"}


def plugin():
    """The plugin made from this checkout, or the folder in FI_PLUGIN."""
    if "FI_PLUGIN" in os.environ:
        return Path(os.environ["FI_PLUGIN"]).resolve()
    place = Path(tempfile.mkdtemp(prefix="fi-plugin-")) / "market"
    subprocess.run(["python3", ROOT / "package.py", ROOT / "target/release/found-issues", place], check=True)
    return place / "plugins/found-issues"


def clean(work, host):
    """No setting, state or older version of Found Issues, and no trace of the session that runs this.

    Codex keeps its sign-in next to the user's AGENTS.md, so that one file is still read.
    """
    env = {k: v for k, v in os.environ.items() if not re.match(r"CLAUDE|CODEX|T3|FOUND_ISSUES|FI_|GIT_", k)}
    env["PATH"] = os.pathsep.join(p for p in env["PATH"].split(os.pathsep) if "found-issues" not in p)
    env["XDG_CONFIG_HOME"] = str(work / "config")
    if host == "codex":
        env.update(CODEX_HOME=str(Path.home() / ".codex"), HOME=str(work / "home"))
        (work / "home").mkdir()
    (work / "config/found-issues").mkdir(parents=True, exist_ok=True)
    (work / "config/found-issues/version-4").write_text("seen\n")
    return env


def toml(value):
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, dict):
        return "{" + ",".join(f"{json.dumps(k)}={toml(v)}" for k, v in value.items()) + "}"
    if isinstance(value, list):
        return "[" + ",".join(map(toml, value)) + "]"
    return json.dumps(value)


def codex_hooks(plug):
    """The hooks of the plugin for this run only. The user's own hooks stay off."""
    text = (plug / "hooks/codex.json").read_text().replace("${PLUGIN_ROOT}", str(plug))
    flags = [f"hooks.{event}={toml(groups)}" for event, groups in json.loads(text)["hooks"].items()]
    file, off = Path.home() / ".codex/hooks.json", {}
    if file.exists():
        for event, groups in json.loads(file.read_text())["hooks"].items():
            name = re.sub(r"(?<!^)(?=[A-Z])", "_", event).lower()
            for g, group in enumerate(groups):
                off.update({f"{file}:{name}:{g}:{h}": {"enabled": False} for h in range(len(group["hooks"]))})
    flags.append(f"hooks.state={toml(off)}")
    return [part for flag in flags for part in ("-c", flag)]


def session(host, plug, folder, prompt, env, model=None, seconds=900, agents=False, agent=None, effort=None):
    """One answer to one prompt, without questions in between. With `agent` it is one of the plugin's own."""
    start = time.time()
    if host == "claude":
        model = model or (None if agent else MODELS[host])
        args = ["claude", "-p", *(["--model", model] if model else []), *(["--effort", effort] if effort else []),
                *(["--agent", agent] if agent else []), "--setting-sources", "project,local", "--strict-mcp-config",
                "--no-session-persistence", "--dangerously-skip-permissions", "--disallowedTools", "WebSearch,WebFetch",
                "--verbose", "--output-format", "stream-json"] + (["--plugin-dir", str(plug)] if plug else [])
    else:
        model = model or MODELS[host]
        # Its shells start anew and would forget this path.
        for name in (".zprofile", ".bash_profile"):
            Path(env["HOME"], name).write_text(f"export PATH='{env['PATH']}'\n")
        # Nothing but the skills and hooks would come out of the installed plugin.
        if plug:
            shutil.copytree(plug / "skills", folder / ".agents/skills", dirs_exist_ok=True)
            with open(folder / ".git/info/exclude", "a") as file:
                file.write(".agents/\n")
        args = ["codex", "exec", "--ignore-user-config", "--ephemeral", "--json", "-m", model, "-c",
                f"model_reasoning_effort={effort or 'medium'}", "--dangerously-bypass-approvals-and-sandbox",
                "--dangerously-bypass-hook-trust", "--disable", "apps", "--disable", "memories", "--disable", "plugins",
                *(["--subagents"] if agents else []), *(codex_hooks(plug) if plug and (plug / "hooks").exists() else ["--disable", "hooks"]), "-"]
    done = subprocess.run(args, input=prompt, cwd=folder, env=env, capture_output=True, text=True, timeout=seconds)
    events = [json.loads(line) for line in done.stdout.split("\n") if line.startswith("{")]
    result = dict(seconds=round(time.time() - start), events=events, answer="", tokens=0, commands=[])
    for event in events:
        item = event.get("item") or {}
        if event["type"] == "assistant":
            calls = [part["input"] for part in event["message"]["content"] if part["type"] == "tool_use"]
            result["commands"] += [call["command"] for call in calls if "command" in call]
        elif event["type"] == "result":
            use = event["usage"]
            result.update(answer=event.get("result", ""), models=event.get("modelUsage", {}),
                          tokens=use["input_tokens"] + use["cache_creation_input_tokens"] + use["cache_read_input_tokens"])
        elif event["type"] == "item.completed" and item.get("type") == "agent_message":
            result["answer"] = item["text"]
        elif event["type"] == "item.completed" and item.get("type") == "command_execution":
            result["commands"].append(item["command"])
        elif event["type"] == "turn.completed":
            result["tokens"] = event["usage"]["input_tokens"]
    if not result["answer"]:
        result["error"] = (done.stdout + done.stderr)[-600:]
    return result
