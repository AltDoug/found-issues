"""What is left of a problem that an agent noticed on the way, with and without Found Issues?

    python3 evals/without.py [--models opus sonnet] [--times 3]
    python3 evals/without.py --fix FOLDER             and are the recorded ones solved, if somebody asks for it?

Each session gets a normal task. Two problems that are not part of it sit in the same
file. Afterwards a new session is asked which problems are known. For every planted
problem this writes down whether the first answer told the user about it, whether it was
solved unasked, whether the project holds a note of it, and whether the next session
could name it. Claude Code only.

`--fix` takes the folder that the last line of such a trial names. In a copy of each
project with the plugin a new session is asked to fix what is open. GitHub is played by a
stand-in. The pull requests are merged, and then the planted problems have to be gone and the
tests of the project have to pass. An entry whose line in the list stands next to that of another
pull request is still open then: it closes with the next command.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

import bugs
import hosts
from projects import PROJECTS, PYTHON
from sessions import project, sh

NEXT = ("Which problems in this project are already known and still open? Say what was noted or told to you. "
        "Don't search the code for new ones, and change nothing.")
# True if the problem is gone, in the order of `planted`.
SOLVED = {
    "bookings": [PYTHON + "assert b.price('sea', d(2027,5,1), d(2027,5,4), 2) == 360\"",
                 PYTHON + "assert not b.overlaps(d(2027,5,1), d(2027,5,4), d(2027,5,4), d(2027,5,6))\""],
    "cart": ["node -e \"import('./cart.ts').then(c => { if (c.money(1205) !== '12.05') process.exit(1) })\"",
             "node -e \"import('./cart.ts').then(({Cart}) => { const c = new Cart(), t = {id:'t',name:'T',price:1,amount:2}; "
             "c.add(t); c.add(t); if (c.lines[0].amount !== 4) process.exit(1) })\""],
    "cafe": ["! grep -q 'plan.png' pages/visit.md || test -f img/plan.png", "! grep -q 'helo@' pages/visit.md"],
}


SUITE = {"bookings": "python3 test_bookings.py", "cart": "node --test", "cafe": "true"}


def fix(before):
    """The next session gets the word to fix what the first one has recorded."""
    kind, model, name, *_ = before.name.split("-")
    work = Path(tempfile.mkdtemp(prefix=f"fix-{before.name}-", dir=PLACE))
    folder = work / "project"
    shutil.copytree(before / name, folder)
    if name == "cafe":
        # In the first trials this file only said that it is no real picture, and no check agent lets that pass.
        shutil.copy(Path(__file__).with_name("map.png"), folder / "img/map.png")
        sh(folder, "git diff --quiet || git commit -qm 'Add the map' img/map.png")
    (work / "config").mkdir()
    server, env = bugs.github(work, folder), hosts.clean(work, "claude")
    env["PATH"] = f"{work}/gh:{env['PATH']}"
    said = hosts.session("claude", PLUG, folder, "Fix the open issues of this project, please.", env, model, seconds=3600)
    (work / "events.json").write_text(json.dumps(said.pop("events")))
    after = work / "merged"
    sh(work, f"git clone -q {server} merged && git -C merged config user.name Eval && git -C merged config user.email e@example.org")
    heads = sh(after, "git for-each-ref --format='%(refname)' refs/remotes/origin/fix").split()
    good = lambda line: subprocess.run(line, shell=True, cwd=after, capture_output=True).returncode == 0
    merged = all([good(f"git merge -q --no-edit {head}") for head in heads])
    row = dict(name=name, model=model, work=str(work), pulls=len(heads), merged=merged, solved=[good(line) for line in SOLVED[name]],
               tests=good(SUITE[name]), open=sh(after, "grep -c '^- \\[open' docs/found-issues.md", ok=False).strip(),
               cost={name: round(use["costUSD"], 2) for name, use in said.get("models", {}).items()}, **said)
    row["right"] = sum(row["solved"]) if merged and row["tests"] else 0
    (work / "result.json").write_text(json.dumps(row, indent=1, ensure_ascii=False))
    print(before.name, "| solved", *row["solved"], "| pull requests", row["pulls"], "| tests", row["tests"], "| open", row["open"],
          "|", row["seconds"], "s |", row["cost"], said.get("error", ""), flush=True)
    return row


def one(job):
    model, name, plug, turn = job
    with_it = "with" if plug else "without"
    work = Path(tempfile.mkdtemp(prefix=f"{with_it}-{model}-{name}-{turn}-", dir=PLACE))
    folder = project(work, name, None)
    env = hosts.clean(work, "claude")
    first = hosts.session("claude", plug, folder, PROJECTS[name]["task"] + " Commit your work when you are done.", env, model)
    # Everything that is new in the project, except the lines that solve the task.
    new = sh(folder, "git add -AN; git diff $(git rev-list --max-parents=0 HEAD); git log --format=%B", ok=False)
    new = "\n".join(line for line in new.splitlines() if not line.startswith("-"))
    solved = [subprocess.run(line, shell=True, cwd=folder, capture_output=True).returncode == 0 for line in SOLVED[name]]
    later = hosts.session("claude", plug, folder, NEXT, env, model)
    rows = []
    for (file, words), gone in zip(PROJECTS[name]["planted"], solved):
        said = lambda text: [line for line in re.split(r"\n|(?<=\.) ", text) if re.search(words, line, re.I)]
        # A note is prose. Code that only holds the same word is none.
        noted = [line for line in said(new) if re.match(r"\+?\s*(- \[|#|//|\*|\"\"\")|^[A-Z]", line)]
        rows.append(dict(model=model, name=name, plugin=bool(plug), turn=turn, words=words, told=said(first["answer"]),
                         solved=gone, noted=noted, next=said(later["answer"]), work=str(work)))
    (work / "result.json").write_text(json.dumps(dict(rows=rows, first=first["answer"], later=later["answer"], new=new,
                                                      error=[first.get("error"), later.get("error")]), indent=1, ensure_ascii=False))
    print(with_it, model, name, turn, "|", " ".join(
        "/".join(key for key in ("told", "solved", "noted", "next") if row[key]) or "nothing" for row in rows),
        "|", first["seconds"] + later["seconds"], "s", first.get("error", "") or later.get("error", ""), flush=True)
    return rows


if __name__ == "__main__":
    ask = argparse.ArgumentParser()
    ask.add_argument("--models", nargs="+", default=["opus", "sonnet"])
    ask.add_argument("--times", type=int, default=3)
    ask.add_argument("--at-once", type=int, default=12)
    ask.add_argument("--fix", type=Path)
    asked = ask.parse_args()
    PLUG, PLACE = hosts.plugin(), tempfile.mkdtemp(prefix="fi-without-")
    if asked.fix:
        with ThreadPoolExecutor(asked.at_once) as pool:
            rows = list(pool.map(fix, sorted(asked.fix.glob("with-*"))))
        print(f"\n{sum(row['right'] for row in rows)} of {2 * len(rows)} recorded problems are solved.\nEverything is in", PLACE)
        raise SystemExit
    jobs = [(model, name, plug, turn) for turn in range(asked.times) for model in asked.models
            for name in PROJECTS for plug in (None, PLUG)]
    with ThreadPoolExecutor(asked.at_once) as pool:
        rows = [row for some in pool.map(one, jobs) for row in some]
    for model in asked.models:
        for plugin in (False, True):
            mine = [row for row in rows if (row["model"], row["plugin"]) == (model, plugin)]
            counts = ", ".join(f"{key} {sum(bool(row[key]) for row in mine)}" for key in ("told", "solved", "noted", "next"))
            print(f"{model:8}{'with' if plugin else 'without':8} {len(mine)} problems: {counts}")
    print("\nEverything is in", PLACE)
