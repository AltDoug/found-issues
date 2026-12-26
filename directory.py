"""Put the edition for OpenAI's plugin directory in a new folder.

The directory of ChatGPT and Codex takes no hooks and no agents. So the program and the
guides of the two agents sit inside one skill, and a setup adds a paragraph to AGENTS.md
that tells every session about the list. The texts are those of the plugin, except
for what `directory/` replaces.
"""
import argparse
import json
from pathlib import Path
import re
import shutil
import tempfile

import package

ROOT = package.ROOT
PAGE = package.PAGE
SHORT = "Remembers bugs agents notice"
# Paragraphs of the skill that make sense without a status line and without version 3.
KEEP = ("What is open.", "Questions.", "Record.", "Close.", "Not now.", "Settings.", "After a merge conflict in the list:")
HELP = ("Every day", "How a fix works", "Settings", "Where things are")


def read(name):
    return (ROOT / name).read_text(encoding="utf-8")


def swap(text, old, new):
    """The text around it may change. Then somebody has to look at this again."""
    if text.count(old) != 1:
        raise ValueError(f"expected once in the texts of the plugin: {old}")
    return text.replace(old, new)


def record():
    """The skill for the list."""
    body = read("skills/found-issues.md").split("\n---\n", 1)[1]
    parts = {re.match(r"\*\*(.+?)\*\*", part)[1]: part for part in body.strip().split("\n\n") if part.startswith("**")}
    text = "\n\n".join(parts[name] for name in KEEP)
    text = re.sub(r" When the user switches Auto-merge on,.*", " Auto-merge does nothing in this edition: every "
                  "pull request waits for the user. Say so when they ask for it.", text)
    head = swap(read("directory/skill.md"), "COMMAND", read("directory/command.md").strip())
    return f"{head}\n{text}\n\n**The user wants to know how it works, or something seems broken:** `help.md` in this folder explains it.\n"


def fix():
    """The way to solve an issue. No skill of its own: Codex would open that one for any “please correct …”."""
    body = read("skills/fix.md").split("\n---\n", 1)[1].strip()
    first, rest = body.split("\n\n", 1)
    if not first.startswith("Use the `found-issues` command as the start of the session wrote it."):
        raise ValueError("skills/fix.md begins in another way now")
    rest = swap(rest, "Start `found-issues:fixer` with", "Start a new subagent that follows `agents/fixer.md` in this folder, with")
    rest = swap(rest, "to `found-issues:checker`", "to a second new one that follows `agents/checker.md`")
    return f"# Solve recorded issues\n\n{read('directory/command.md').strip()}\n\n{rest}\n"


def guide():
    parts = dict(re.findall(r"^## (.+)\n([\s\S]*?)(?=^## |\Z)", read("help.md"), re.M))
    parts["Settings"] = re.sub(r"^\| (?:Auto-merge|Always wait for me) .*\n", "", parts["Settings"], flags=re.M)
    parts["Settings"] = re.sub(r"\*\*(?:Auto-merge is careful\.|In Antigravity)\*\*[\s\S]*?(?:\n\n|\Z)", "", parts["Settings"])
    parts["Settings"] = swap(parts["Settings"], "auto takes Sonnet, and Gemini Neon in Antigravity. Or", "auto leaves the choice to Codex. Or")
    parts["Settings"] = swap(parts["Settings"], "auto takes Opus at high effort, and Gemini Helium in Antigravity", "The same for the check")
    parts["Settings"] = swap(parts["Settings"], "use Opus for the checks", "at most 5 fixes a day")
    text = "\n".join(f"## {name}\n{parts[name]}".rstrip() + "\n" for name in HELP)
    intro = ("# Found Issues\n\nYour agent notices problems while it does something else. Found Issues writes them down once, and "
             "they stay known\nuntil they are solved. Everything stays in one Markdown file in your project.\n")
    return f"{intro}\n{text}\n{read('directory/help.md')}"


def manifest():
    base = json.loads(json.dumps(package.manifests()[".codex-plugin/plugin.json"]))
    del base["hooks"]
    base["interface"].update(
        shortDescription=SHORT, longDescription=read("directory/about.md").strip(), supportURL=f"{PAGE}/issues",
        privacyPolicyURL=f"{PAGE}/blob/main/docs/privacy.md", termsOfServiceURL=f"{PAGE}/blob/main/LICENSE",
        defaultPrompt=["What issues are open?", "Remember that the price in the welcome email is old.",
                       "Fix the oldest open issue."])
    return {**base, "skills": "./skills/", "requires_local_executor": True,
            "extensions": {"com.openai": {"onboardingSkill": "./skills/setup/SKILL.md"}}}


def stage(programs, destination):
    if destination.exists() or destination.is_symlink():
        raise ValueError("choose a new folder")
    with tempfile.TemporaryDirectory(dir=destination.parent) as scratch:
        whole, ready = Path(scratch) / "whole", Path(scratch) / "ready"
        package.stage(programs, whole)
        plugin, skill = whole / "plugins/found-issues", ready / "skills/found-issues"
        skill.mkdir(parents=True)
        for part in ("bin", "programs", "agents"):
            if (plugin / part).exists():
                shutil.copytree(plugin / part, skill / part)
        for name in ("LICENSE", "SECURITY.md", "assets"):
            (shutil.copytree if (plugin / name).is_dir() else shutil.copyfile)(plugin / name, ready / name)
        setup = swap(read("directory/setup.md"), "LINES", read("directory/lines.md").strip())
        for name, text in {".codex-plugin/plugin.json": json.dumps(manifest(), indent=2, ensure_ascii=False) + "\n",
                           "README.md": guide(), "skills/found-issues/help.md": guide(), "skills/found-issues/SKILL.md": record(),
                           "skills/found-issues/fix.md": fix(), "skills/setup/SKILL.md": setup}.items():
            package.write(ready / name, text)
        ready.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("programs", type=Path, help="as for package.py")
    parser.add_argument("destination", type=Path, help="a new folder")
    args = parser.parse_args()
    try:
        many = args.programs.is_dir()
        stage(package.built(args.programs) if many else {package.here(): args.programs}, args.destination)
    except (ValueError, OSError) as error:
        parser.error(str(error))
