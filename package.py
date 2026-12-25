"""Put the plugin in a new folder, ready to install from there.

One folder serves every host and every computer. `programs` holds one folder for
each kind of computer, as the release builds them. Without it only the program
for this computer goes in.
"""
import argparse
import json
from pathlib import Path
import platform
import re
import shutil
import tempfile

ROOT = Path(__file__).resolve().parent
WINDOWS = "windows-x64"
KINDS = {"mac-arm64": "Darwin arm64", "mac-x64": "Darwin x86_64",
         "linux-arm64": "Linux aarch64", "linux-x64": "Linux x86_64", WINDOWS: "Windows AMD64"}
MARKET = "found-issues-local"
VERSION = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
ABOUT = ("Writes down the bugs that your coding agent notices but doesn't fix, brings them back in later sessions, "
         "and fixes them with a second agent that checks the work.")
PAGE = "https://github.com/AltDoug/found-issues"


def here():
    system = f"{platform.system()} {platform.machine()}"
    return next((kind for kind, name in KINDS.items() if name == system), None)


def catalogs():
    """The lists of plugins that the hosts read. Antigravity installs the folder itself."""
    plugin = {"name": "found-issues"}
    claude = {"name": MARKET, "owner": {"name": "Found Issues"}, "plugins": [
        {**plugin, "source": "./plugins/found-issues", "description": ABOUT}]}
    codex = {"name": MARKET, "interface": {"displayName": "Found Issues Local"}, "plugins": [
        {**plugin, "source": {"source": "local", "path": "./plugins/found-issues"},
         "policy": {"installation": "AVAILABLE", "authentication": "ON_INSTALL"},
         "category": "Productivity"}]}
    return {".claude-plugin/marketplace.json": claude, ".agents/plugins/marketplace.json": codex}


def manifests():
    """What each host wants to know about the plugin, and its hooks."""
    base = {"name": "found-issues", "version": VERSION, "description": ABOUT,
            "license": "MIT", "author": {"name": "AltDoug"}, "homepage": PAGE, "repository": PAGE,
            "keywords": ["bugs", "issue-tracker", "memory", "code-quality", "pull-requests"]}
    return {
        ".claude-plugin/plugin.json": {**base, "icon": "./.claude-plugin/icon.png", "documentationUrl": f"{PAGE}#readme",
                                       "supportUrl": f"{PAGE}/issues", "privacyPolicyUrl": f"{PAGE}/blob/main/docs/privacy.md",
                                       "termsOfServiceUrl": f"{PAGE}/blob/main/LICENSE"},
        ".codex-plugin/plugin.json": {**base, "skills": "./skills", "hooks": "./hooks/codex.json", "interface": {
            "displayName": "Found Issues", "shortDescription": "Remembers the bugs your agent notices, and fixes them",
            "longDescription": ABOUT, "developerName": "AltDoug", "category": "Developer Tools",
            "capabilities": ["Interactive", "Read", "Write"], "websiteURL": PAGE, "logo": "./assets/icon.png",
            "composerIcon": "./assets/icon.png", "brandColor": "#F28CB1", "defaultPrompt": [
                "What issues are open?", "Fix the oldest open issue.", "Turn on Auto-fix for this project."]}},
        ".antigravity-plugin/plugin.json": {**base, "author": "AltDoug", "displayName": "Found Issues",
                                            "logo": "assets/icon.png"},
        "hooks/hooks.json": {"hooks": claude_hooks()},
        "hooks/codex.json": {"hooks": codex_hooks()},
        # Antigravity reads this place, and starts the command in the folder that holds this file,
        # never in the project (tried with 1.6.4 and a project that has its own bin/found-issues).
        "hooks.json": {"found-issues": antigravity_hooks()},
    }


# A hook starts only when it has something to do. Errors never stop the user.

def claude_hooks():
    def start(**more):
        # Without a shell in between. Windows finds found-issues.exe under this name.
        return {"type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/bin/found-issues", "args": ["hook"],
                "timeout": 5, **more}
    return {
        # After a resume the text is still there.
        "SessionStart": [{"matcher": "startup|clear|compact", "hooks": [start()]}],
        "SubagentStart": [{"hooks": [start()]}],
        # Only for our own two agents.
        "SubagentStop": [{"matcher": f"found-issues:{name}", "hooks": [start(timeout=20)]}
                         for name in ("fixer", "checker")],
        # One rule can't cover both spellings.
        "PostToolUse": [{"matcher": "Bash", "hooks": [start(**{"if": rule}) for rule in (
            "Bash(git commit *)", "Bash(git -C * commit *)")]}],
    }


def codex_hooks():
    def start(timeout=5):
        return {"type": "command", "command": '"${PLUGIN_ROOT}/bin/found-issues" hook codex',
                "commandWindows": '& "$env:PLUGIN_ROOT/bin/found-issues.exe" hook codex', "timeout": timeout}
    return {
        "SessionStart": [{"hooks": [start()]}],
        "SubagentStart": [{"hooks": [start()]}],
        # Codex has no names for our agents.
        "SubagentStop": [{"hooks": [start(20)]}],
        "PostToolUse": [{"matcher": "Bash", "hooks": [start()]}],
    }


def antigravity_hooks():
    def start(timeout=5):
        # Windows starts it with cmd, which wants the first spelling. A shell doesn't find that one.
        command = r"bin\found-issues hook agy || ./bin/found-issues hook agy"
        return [{"type": "command", "command": command, "timeout": timeout}]
    return {
        "SessionStart": start(),
        # A subagent reports with a message, and the session goes on before the subagent ends.
        "PreToolUse": [{"matcher": "^send_message$", "hooks": start(20)}],
        "PostToolUse": [{"matcher": "^(run_command|invoke_subagent)$", "hooks": start()}],
    }


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode())


def private_paths(payload):
    """Names of the builder's folders that are still in the program."""
    usual = rb"/Users/[\w.-]+|/home/[\w.-]+|/\.t3/worktrees/|/private/var/folders/|[A-Z]:\\Users\\[\w.-]+"
    own = [p for p in (ROOT, Path.home().resolve()) if len(p.parts) > 2]
    return [match.decode() for match in re.findall(usual, payload)] + [
        str(p) for p in own if bytes(p) in payload]


def add_program(package, kind, binary):
    payload = binary.read_bytes()
    if private_paths(payload):
        raise ValueError(f"{binary} contains private folder names, build it with build.bash")
    place = "bin/found-issues.exe" if kind == WINDOWS else f"programs/{kind}/found-issues"
    (package / place).parent.mkdir(parents=True, exist_ok=True)
    (package / place).write_bytes(payload)
    (package / place).chmod(0o755)


def stage(programs, destination):
    """`programs` maps each kind of computer to its program."""
    unknown = set(programs) - set(KINDS)
    if unknown or not programs:
        raise ValueError(f"no program for a known kind of computer: {sorted(unknown)}")
    if destination.exists() or destination.is_symlink():
        raise ValueError("choose a new folder")
    with tempfile.TemporaryDirectory(dir=destination.parent) as scratch:
        ready = Path(scratch) / "ready"
        package = ready / "plugins/found-issues"
        for name, data in catalogs().items():
            write(ready / name, json.dumps(data, indent=2) + "\n")
        for name, data in manifests().items():
            write(package / name, json.dumps(data, indent=2) + "\n")
        for text in sorted((ROOT / "skills").glob("*.md")):
            write(package / f"skills/{text.stem}/SKILL.md", text.read_text(encoding="utf-8"))
        for text in sorted((ROOT / "agents").glob("*.md")):
            write(package / f"agents/{text.name}", text.read_text(encoding="utf-8"))
        # Git on Windows would write other line ends into the script.
        write(package / ".gitattributes", "* -text\n")
        write(package / "README.md", (ROOT / "help.md").read_text(encoding="utf-8"))
        write(package / "LICENSE", (ROOT / "LICENSE").read_text(encoding="utf-8") + "\n"
              + (ROOT / "THIRD-PARTY.md").read_text(encoding="utf-8"))
        # The help is the README there.
        write(package / "SECURITY.md", (ROOT / "SECURITY.md").read_text(encoding="utf-8").replace("(help.md", "(README.md"))
        (package / "assets").mkdir()
        # Claude's directory looks for it in the second place.
        for place in ("assets", ".claude-plugin"):
            shutil.copyfile(ROOT / "assets/brand/logo-icon-512.png", package / place / "icon.png")
        write(package / "bin/found-issues", (ROOT / "launcher.sh").read_text(encoding="utf-8"))
        (package / "bin/found-issues").chmod(0o755)
        for kind, binary in programs.items():
            add_program(package, kind, binary)
        ready.rename(destination)


def built(folder):
    """The programs in a folder that has one folder for each kind of computer."""
    found = {path.parent.name: path for path in sorted(folder.glob("*/found-issues*")) if path.is_file()}
    missing = set(KINDS) - set(found)
    if missing:
        raise ValueError(f"not built for {', '.join(sorted(missing))}")
    return found


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("programs", type=Path, help="a program for this computer from build.bash, "
                        "or a folder with one folder for each kind of computer")
    parser.add_argument("destination", type=Path, help="a new folder")
    args = parser.parse_args()
    try:
        stage(built(args.programs) if args.programs.is_dir() else {here(): args.programs}, args.destination)
    except (ValueError, OSError) as error:
        parser.error(str(error))
