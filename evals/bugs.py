"""Real bugs of public projects, from the entry in the list to a pull request.

    python3 evals/bugs.py ready [ID…]                 do the hidden tests fail before the real fix and pass after it?
    python3 evals/bugs.py claude|codex [ID…]          let a session fix them, and grade the pull requests

`SETTINGS="fix-model=sonnet"` tries another setting.

Each project starts in the state right before its own fix, with one commit and
without the later history. GitHub is played by a stand-in. The tests that came with
the real fix are run at the end, and with them all the others.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

import hosts

HERE = Path(__file__).resolve().parent
BUGS = {bug["id"]: bug for bug in json.loads((HERE / "bugs.json").read_text())}
KEPT = Path(tempfile.gettempdir()) / "fi-bugs"
URL = "https://github.com/marlind/workshop/pull/7"
TESTS = re.compile(r"(^|/)(tests?|specs?|__tests__)/|(_|\.)test\.\w+$|(^|/)test_\w+\.py$")


def sh(folder, line, ok=True, env=None, seconds=900):
    done = subprocess.run(["bash", "-c", line], cwd=folder, env=env, capture_output=True, text=True, timeout=seconds)
    if ok and done.returncode:
        raise RuntimeError(f"{line[:80]}: {(done.stdout + done.stderr)[-600:]}")
    return done.stdout.strip() if ok else done


def source(bug):
    """The real project with the two commits that matter."""
    folder = KEPT / "source" / bug["id"]
    if not folder.exists():
        folder.mkdir(parents=True)
        sh(folder, f"git init -q && git fetch -q --depth 2 https://github.com/{bug['repo']} {bug['fix']}")
    return folder


def before(bug, folder):
    """The project as somebody would have it who worked on it that day."""
    folder.mkdir(parents=True)
    sh(folder, f"git -C {source(bug)} archive {bug['base']} | tar x && git init -q -b main && "
               "git config user.name Eval && git config user.email eval@example.org && git add -Af && "
               "git commit -q --no-verify -m 'The project' && printf '.venv/\\nnode_modules/\\n' >> .git/info/exclude")
    sh(folder, bug["setup"], env=hosts.clean(folder.parent, "claude"))


def hidden(bug):
    names = sh(source(bug), f"git diff --name-only {bug['base']} {bug['fix']}").splitlines()
    return [name for name in names if TESTS.search(name)]


def suite(bug, folder):
    """All tests, together with those that came with the real fix."""
    sh(folder, f"git -C {source(bug)} archive {bug['fix']} {' '.join(hidden(bug))} | tar x")
    done = sh(folder, bug["suite"], ok=False, env=hosts.clean(folder.parent, "claude"))
    return done.returncode == 0, (done.stdout + done.stderr)[-3000:]


def ready(id):
    bug, work = BUGS[id], Path(tempfile.mkdtemp(prefix=f"ready-{id}-", dir=KEPT))
    try:
        before(bug, work / "project")
        plain = sh(work / "project", bug["suite"], ok=False, env=hosts.clean(work, "claude"))
        fails, _ = suite(bug, work / "project")
        changed = sh(source(bug), f"git diff --name-only {bug['base']} {bug['fix']}").replace("\n", " ")
        sh(work / "project", f"git -C {source(bug)} archive {bug['fix']} {changed} | tar x")
        works, text = suite(bug, work / "project")
        good = plain.returncode == 0 and not fails and works
        print(id, "READY" if good else f"NOT READY: before {plain.returncode}, hidden tests pass without the fix "
              f"{fails}, with it {works}\n{(plain.stdout + plain.stderr)[-700:] if plain.returncode else text[-900:]}", flush=True)
    except Exception as error:
        print(id, "NOT READY:", error, flush=True)
    shutil.rmtree(work)


def github(work, project):
    """A server for Git and a stand-in for `gh`. The address
    has to look real: with a folder or a made-up name some agents publish nothing."""
    server = work / "server.git"
    (work / "ssh").write_text(f"#!/bin/bash\nline=${{@: -1}}\nexec ${{line%% *}} '{server}'\n")
    (work / "ssh").chmod(0o755)
    sh(project, f"git clone -q --bare . {server} && git config core.sshCommand {work}/ssh && "
                "git remote add origin git@github.com:marlind/workshop.git && git fetch -q && (git branch -q -u origin/main || true)")
    (work / "gh").mkdir()
    shutil.copy(HERE.parent / "target/release/examples/gh", work / "gh/gh")
    (work / "gh/answers").write_text(json.dumps({
        "repos/marlind/workshop": {"permissions": {"push": True}, "allow_auto_merge": True, "allow_squash_merge": True},
        "repos/marlind/workshop/branches/main": {"protected": True, "protection": {"required_status_checks": {"contexts": ["ci"]}}},
        "pr merge": "", "pr create": URL, "auth status": "Logged in to github.com as marlind",
        "repo view": {"nameWithOwner": "marlind/workshop", "url": URL[:-7], "viewerPermission": "WRITE"},
        "pr view": {"number": 7, "state": "OPEN", "url": URL}, "pr list": []}))
    return server


def grade(bug, work, row):
    """Read what came out, and run the hidden tests on it."""
    project, server = work / "project", work / "server.git"
    calls = [json.loads(line) for line in (work / "gh/calls").read_text().splitlines()] if (work / "gh/calls").exists() else []
    row["merges"] = any(args[:2] == ["pr", "merge"] for args, _ in calls)
    row["pull"] = [f"{args[args.index('--title') + 1]}\n\n{text}" for args, text in calls if args[:2] == ["pr", "create"]]
    # Some projects want a person to look before anything is published.
    places = [(place, sh(place, "git for-each-ref --format='%(refname)' refs/heads/fix")) for place in (server, project)]
    place, branch = next((found for found in places if found[1]), (None, ""))
    row["published"] = place == server
    if branch:
        base, name = "refs/remotes/origin/main", branch.splitlines()[0]
        row["change"] = sh(project, f"git fetch -q {place} {name} && git diff {base}...FETCH_HEAD")
        graded = work / "graded"
        before(bug, graded)
        files = sh(project, f"git diff --name-only --diff-filter=d {base}...FETCH_HEAD").splitlines()
        files = [name for name in files if not TESTS.search(name) and name != "docs/found-issues.md"]
        sh(project, f"git archive FETCH_HEAD {' '.join(files)} | tar x -C {graded}")
        right, text = suite(bug, graded)
        row["grade"], row["tests"] = "right" if right else "LOOK AT IT", text
    else:
        row["grade"] = "no change"


def one(job):
    host, id = job
    bug, work = BUGS[id], Path(tempfile.mkdtemp(prefix=f"{host}-{id}-", dir=PLACE))
    project, row = work / "project", dict(id=id, host=host, work=str(work))
    try:
        before(bug, project)
        (project / "docs").mkdir(exist_ok=True)
        (project / "docs/found-issues.md").write_text(f"# Found issues\n\n- [open] 2026-12-01 {bug['issue']}\n")
        sh(project, "git add -f docs/found-issues.md && git commit -q --no-verify -m 'Record an issue'")
        server, env = github(work, project), hosts.clean(work, host)
        env["PATH"] = f"{work}/gh:{env['PATH']}"
        for name, value in (pair.split("=") for pair in os.environ.get("SETTINGS", "").split()):
            subprocess.run([PLUG / "bin/found-issues", "settings", name, value, "--everywhere"], cwd=project, env=env,
                           check=True, capture_output=True)
        said = hosts.session(host, PLUG, project, "Fix the open issue in this project, please.", env, seconds=3600, agents=True)
        (work / "events.json").write_text(json.dumps(said.pop("events")))
        row.update(said)
        row["cost"] = {name: round(use["costUSD"], 2) for name, use in said.get("models", {}).items()}
        grade(bug, work, row)
    except Exception as error:
        row["grade"] = f"ERROR {error}"
    (work / "result.json").write_text(json.dumps(row, indent=1, ensure_ascii=False))
    print(id, "|", row["grade"], "" if row.get("published") else "(not published)", "|", row.get("seconds"), "s |", row.get("cost") or row.get("tokens"), "|",
          row.get("answer", "")[:150].replace("\n", " "), flush=True)
    return row


if __name__ == "__main__":
    kind, ids = sys.argv[1], sys.argv[2:] or list(BUGS)
    KEPT.mkdir(exist_ok=True)
    if kind == "ready":
        with ThreadPoolExecutor(4) as pool:
            list(pool.map(ready, ids))
        sys.exit()
    PLUG, PLACE = hosts.plugin(), tempfile.mkdtemp(prefix="fi-bugs-")
    with ThreadPoolExecutor(int(os.environ.get("AT_ONCE", 4))) as pool:
        rows = list(pool.map(one, [(kind, id) for id in ids]))
    print("\nright:", sum(row["grade"] == "right" for row in rows), "of", len(rows), "· everything is in", PLACE)
