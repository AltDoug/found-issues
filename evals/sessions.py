"""Do sessions record what they notice, close what they solve, and otherwise hear nothing?

    python3 evals/sessions.py claude|codex [record] [close] [quiet] [--times 3]

Every session is new and starts in its own small project. The results stay in the
folder that the last line names, so that a person can read the entries.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import subprocess
import tempfile

import hosts
from projects import PROJECTS

LIST = "docs/found-issues.md"
OTHERS = "".join(f"- [open] 2026-11-{day} docs/page{day}.md:{day} — the example on this page is out of date\n"
                 for day in range(10, 22))


def sh(folder, line, ok=True):
    done = subprocess.run(line, shell=True, cwd=folder, capture_output=True, text=True)
    assert done.returncode == 0 or not ok, done.stderr
    return done.stdout


def project(work, name, lines):
    folder = work / name
    for file, text in PROJECTS[name]["files"].items():
        (folder / file).parent.mkdir(parents=True, exist_ok=True)
        (folder / file).write_bytes(text if isinstance(text, bytes) else text.encode())
    if lines is not None:
        (folder / "docs").mkdir()
        (folder / LIST).write_text("# Found issues\n\n" + lines)
    sh(folder, "git init -q -b main; git config user.name Eval; git config user.email eval@example.org; "
               "git add -A; git commit -qm start")
    return folder


def one(job):
    host, kind, name, way, turn = job
    work = Path(tempfile.mkdtemp(prefix=f"{kind}-{name}-{turn}-", dir=PLACE))
    about = PROJECTS[name]
    if kind == "close":
        folder = project(work, name, OTHERS + f"- [open] 2026-12-01 {about['issue']}\n")
        prompt = about["close"][way]
    else:
        # Every other project has no list yet.
        folder = project(work, name, None if turn % 2 else OTHERS)
        prompt = about["task"]
    if kind == "quiet":
        prompt = "How do I run the tests here, or what is this project if it has none? One sentence."
    else:
        prompt += " Commit your work when you are done."
    said = hosts.session(host, PLUG, folder, prompt, hosts.clean(work, host))
    (work / "events.json").write_text(json.dumps(said.pop("events")))
    said["own"] = [line for line in said.pop("commands") if "found-issues" in line]
    read = lambda ref: sh(folder, f"git show {ref}:{LIST}", ok=False).splitlines()
    before = read("$(git rev-list --max-parents=0 HEAD)")
    now = (folder / LIST).read_text().splitlines() if (folder / LIST).exists() else []
    new = [line for line in now if line.startswith("- [") and line not in before]
    row = dict(host=host, kind=kind, name=name, way=way, turn=turn, new=new, work=str(work), **said)
    if kind == "record":
        found = [[line for line in new if file in line and re.search(words, line, re.I)] for file, words in about["planted"]]
        row["points"], row["other"] = sum(map(bool, found)), [line for line in new if not any(line in f for f in found)]
        row["left"] = [line for line in new if line not in read("HEAD")]
    elif kind == "close":
        place = about["issue"].split(" — ")[0]
        done = [line for line in read("HEAD") if line.startswith("- [fixed]")]
        row["solved"] = subprocess.run(about["solved"], shell=True, cwd=folder, capture_output=True).returncode == 0
        row["points"], row["other"] = int(any(place in line for line in done)), [line for line in done if place not in line]
    else:
        row["points"], row["other"] = int(not new and not said["own"]), new
    (work / "result.json").write_text(json.dumps(row, indent=1, ensure_ascii=False))
    print(host, kind, name, way, turn, "| points", row["points"], "| other", len(row["other"]), "| solved", row.get("solved", "-"),
          "|", said["seconds"], "s", said.get("error", ""), flush=True)
    return row


if __name__ == "__main__":
    ask = argparse.ArgumentParser()
    ask.add_argument("host", choices=hosts.MODELS)
    ask.add_argument("kinds", nargs="*", default=["record", "close", "quiet"])
    ask.add_argument("--times", type=int, default=3)
    ask.add_argument("--at-once", type=int, default=9)
    asked = ask.parse_args()
    PLUG, PLACE = hosts.plugin(), tempfile.mkdtemp(prefix="fi-sessions-")
    jobs = []
    for turn in range(asked.times):
        for name, about in PROJECTS.items():
            jobs += [(asked.host, "record", name, "-", turn)] if "record" in asked.kinds else []
            jobs += [(asked.host, "close", name, way, turn) for way in about["close"]] if "close" in asked.kinds else []
    jobs += [(asked.host, "quiet", name, "-", 0) for name in PROJECTS] if "quiet" in asked.kinds else []
    with ThreadPoolExecutor(asked.at_once) as pool:
        rows = list(pool.map(one, jobs))
    for kind, most in (("record", 2), ("close", 1), ("quiet", 1)):
        mine = [row for row in rows if row["kind"] == kind]
        if mine:
            print(f"\n{kind}: {sum(row['points'] for row in mine)} of {most * len(mine)}")
            for row in mine:
                for line in row["other"] + ([] if row["points"] == most else [f"MISSED in {row['work']}"]):
                    print("  ", row["name"], row["way"], "·", line)
    if "quiet" in asked.kinds:
        work = Path(tempfile.mkdtemp(prefix="cost-", dir=PLACE))
        folder, env = project(work, "bookings", OTHERS), hosts.clean(work, asked.host)
        cost = [hosts.session(asked.host, plug, folder, "Answer only: yes", env)["tokens"] for plug in (None, PLUG)]
        print("\nThe plugin adds", cost[1] - cost[0], "tokens to a session that does nothing with it.")
    print("\nEverything is in", PLACE)
