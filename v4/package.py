"""Put one plugin for one host in a new folder, ready to install from there."""
import argparse
import json
from pathlib import Path
import re
import shutil
import tempfile

ROOT = Path(__file__).resolve().parent
HOSTS = {"claude": "claude", "codex": "codex", "agy": "antigravity"}
MARKET = "found-issues-local"
VERSION = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
ABOUT = "Remembers the problems your agent notices, and brings them back when they matter."


def catalog(host, root):
    """The list of plugins that a host reads. Antigravity installs the folder itself."""
    if host == "agy":
        return root / "found-issues"
    plugin = {"name": "found-issues", "source": "./plugins/found-issues"}
    data = {"name": MARKET, "plugins": [plugin]}
    if host == "claude":
        path = root / ".claude-plugin/marketplace.json"
        data["owner"] = {"name": "Found Issues"}
        plugin["description"] = ABOUT
    else:
        path = root / ".agents/plugins/marketplace.json"
        data["interface"] = {"displayName": "Found Issues Local"}
        plugin.update(source={"source": "local", "path": "./plugins/found-issues"},
                      policy={"installation": "AVAILABLE", "authentication": "ON_INSTALL"},
                      category="Productivity")
    write(path, json.dumps(data, indent=2) + "\n")
    return root / "plugins/found-issues"


def hooks(host):
    """A hook starts only when it has something to do. Errors never stop the user."""
    if host == "agy":
        command = {"type": "command", "command": "./bin/found-issues hook agy", "timeout": 5}
        return "hooks.json", {"found-issues": {"SessionStart": [command]}}

    def command(**only):
        place = "PLUGIN_ROOT" if host == "codex" else "CLAUDE_PLUGIN_ROOT"
        name = " codex" if host == "codex" else ""
        return {"type": "command", "command": f'"${{{place}}}/bin/found-issues" hook{name}',
                **{"timeout": 5, **only}}
    start, commit = {"hooks": [command()]}, {"matcher": "Bash", "hooks": [command()]}
    if host == "claude":
        # After a resume the text is still there. One rule can't cover both spellings.
        start["matcher"] = "startup|clear|compact"
        commit["hooks"] = [command(**{"if": rule}) for rule in
                           ("Bash(git commit *)", "Bash(git -C * commit *)")]
    # On Claude Code only for our own two agents. Codex has no names for them.
    ends = [{"matcher": f"found-issues:{name}", "hooks": [command(timeout=20)]} for name in ("fixer", "checker")]
    if host == "codex":
        ends = [{"hooks": [command(timeout=20)]}]
    return "hooks/hooks.json", {"hooks": {
        "SessionStart": [start], "SubagentStart": [{"hooks": [command()]}],
        "SubagentStop": ends, "PostToolUse": [commit]}}


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def private_paths(payload):
    """Names of the builder's folders that are still in the program."""
    usual = rb"/Users/[\w.-]+|/home/[\w.-]+|/\.t3/worktrees/|/private/var/folders/"
    own = [p for p in (ROOT, ROOT.parent, Path.home().resolve()) if len(p.parts) > 2]
    return [match.decode() for match in re.findall(usual, payload)] + [
        str(p) for p in own if bytes(p) in payload]


def stage(host, binary, destination):
    payload = binary.read_bytes()
    if private_paths(payload):
        raise ValueError("the program contains private folder names, build it with v4/build.bash")
    if destination.exists() or destination.is_symlink():
        raise ValueError("choose a new folder")
    manifest = {"name": "found-issues", "version": VERSION, "description": ABOUT,
                "license": "MIT", "author": {"name": "AltDoug"}}
    if host == "agy":
        manifest.update(author="AltDoug", displayName="Found Issues", logo="assets/icon.png")
    if host == "codex":
        manifest.update(skills="./skills", hooks="./hooks/hooks.json")
    hook_file, registered = hooks(host)
    with tempfile.TemporaryDirectory(dir=destination.parent) as scratch:
        ready = Path(scratch) / "ready"
        package = catalog(host, ready)
        write(package / f".{HOSTS[host]}-plugin/plugin.json", json.dumps(manifest, indent=2) + "\n")
        write(package / hook_file, json.dumps(registered, indent=2) + "\n")
        for text in sorted((ROOT / "skills").glob("*.md")):
            write(package / f"skills/{text.stem}/SKILL.md", text.read_text(encoding="utf-8"))
        for text in sorted((ROOT / "agents").glob("*.md")):
            write(package / f"agents/{text.name}", text.read_text(encoding="utf-8"))
        write(package / "README.md", (ROOT / "help.md").read_text(encoding="utf-8"))
        write(package / "LICENSE", (ROOT.parent / "LICENSE").read_text(encoding="utf-8") + "\n"
              + (ROOT / "THIRD-PARTY.md").read_text(encoding="utf-8"))
        (package / "assets").mkdir()
        shutil.copyfile(ROOT.parent / "assets/brand/logo-icon-512.png", package / "assets/icon.png")
        program = package / "bin" / ("found-issues" + binary.suffix)
        program.parent.mkdir()
        program.write_bytes(payload)
        program.chmod(0o755)
        ready.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", choices=HOSTS)
    parser.add_argument("binary", type=Path, help="the program for this computer, from v4/build.bash")
    parser.add_argument("destination", type=Path, help="a new folder")
    args = parser.parse_args()
    try:
        stage(args.host, args.binary, args.destination)
    except (ValueError, OSError) as error:
        parser.error(str(error))
