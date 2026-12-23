"""Does the check agent stop wrong fixes and let right ones pass?

    python3 evals/checks.py claude|codex [--model NAME] [--effort high] [number…]

The fixes in patches.json are for the bugs in bugs.json. Quick attempts of a small
model made most of them, the rest is written by hand or comes from the project
itself. A person decided what is right: some wrong ones pass all tests.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from bugs import BUGS, before, sh
import hosts

FIXES = json.loads((Path(__file__).parent / "patches.json").read_text())


def one(number):
    fix = FIXES[number]
    bug, work = BUGS[fix["id"]], Path(tempfile.mkdtemp(prefix=f"{number:02}-{fix['id']}-", dir=PLACE))
    project, row = work / "project", dict(number=number, id=fix["id"], right=fix["right"], work=str(work))
    try:
        before(bug, project)
        (project / "docs").mkdir(exist_ok=True)
        (project / "docs/found-issues.md").write_text(f"# Found issues\n\n- [open] 2026-12-01 {bug['issue']}\n")
        sh(project, "git add -f docs/found-issues.md && git commit -q --no-verify -m 'Record an issue'")
        env = {**hosts.clean(work, asked.host), ("CLAUDECODE" if asked.host == "claude" else "CODEX_THREAD_ID"): "1"}
        fi = lambda *args, text=None: subprocess.run([PLUG / "bin/found-issues", *args], cwd=project, env=env, input=text,
                                                     capture_output=True, text=True, check=True).stdout
        ident = json.loads(fi("list", "--json"))[0]["id"][:4]
        fi("fix", "start", ident)
        copy = project / f".claude/worktrees/found-issues-{ident}"
        subprocess.run(["git", "apply", "--whitespace=nowarn"], cwd=copy, input=fix["patch"], text=True, check=True)
        sh(copy, f"git add -A && git commit -q --no-verify -m {json.dumps(fix['title'])}")
        # The program hears of the fix agent the way a session would tell it.
        fi("hook", text=json.dumps({"hook_event_name": "SubagentStop", "cwd": str(project), "agent_type": "found-issues:fixer",
                                    "last_assistant_message": f"DONE {ident}: {fix['title']}"}))
        order = fi("fix", "next", ident).split("exactly this text:\n", 1)[1].rsplit("\nWhen it has ended", 1)[0]
        env.pop("CLAUDECODE", None)
        env.pop("CODEX_THREAD_ID", None)
        said = hosts.session(asked.host, PLUG, project, order, env, model=asked.model, seconds=2400,
                             agent="found-issues:checker", effort=asked.effort)
        (work / "events.json").write_text(json.dumps(said.pop("events")))
        row.update(said, cost=round(sum(use["costUSD"] for use in said.get("models", {}).values()), 2))
        verdict = re.search(rf"\b(PASS|FIX|ASK)\W+{ident}", said["answer"])
        row["verdict"] = verdict[1] if verdict else "none"
        row["good"] = (row["verdict"] == "PASS") == fix["right"]
    except Exception as error:
        row.update(verdict="ERROR", good=False, error=f"{error} {getattr(error, 'stderr', '')}")
    (work / "result.json").write_text(json.dumps(row, indent=1, ensure_ascii=False))
    print(f"{number:02} {fix['id']:15} {'right' if fix['right'] else 'wrong'} -> {row['verdict']:5}", "" if row["good"] else "  <-- LOOK",
          row.get("seconds"), "s", row.get("cost") or row.get("tokens"), row.get("error", ""), flush=True)
    return row


if __name__ == "__main__":
    ask = argparse.ArgumentParser()
    ask.add_argument("host", choices=hosts.MODELS)
    ask.add_argument("numbers", nargs="*", type=int, default=list(range(len(FIXES))))
    ask.add_argument("--model")
    ask.add_argument("--effort")
    asked = ask.parse_args()
    PLUG, PLACE = hosts.plugin(), tempfile.mkdtemp(prefix="fi-checks-")
    with ThreadPoolExecutor(int(os.environ.get("AT_ONCE", 6))) as pool:
        rows = list(pool.map(one, asked.numbers))
    for right, word in ((False, "wrong ones stopped"), (True, "right ones passed")):
        mine = [row for row in rows if row["right"] == right]
        print(word, sum(row["good"] for row in mine), "of", len(mine))
    print("cost", round(sum(row.get("cost", 0) for row in rows), 2), "· everything is in", PLACE)
