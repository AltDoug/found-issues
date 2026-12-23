"""Measure the shipped repair prompt on mined bugs. Every request uses the signed-in subscription."""
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

import corpus

sys.path.insert(0, str(corpus.REPO / "v4"))
from pilot import context, job, models, process  # noqa: E402


def one_run(case, candidate):
    """The native verifier's rule. One unbroken change that touches the cited line."""
    with tempfile.TemporaryDirectory() as folder:
        for name, text in (("a", case["bug"]), ("b", candidate)):
            Path(folder, name).write_text(text)
        diff = subprocess.run(["git", "diff", "--no-index", "-U0", "a", "b"], cwd=folder,
                              capture_output=True, text=True).stdout
    hunks = re.findall(r"(?m)^@@ -(\d+)(?:,(\d+))? ", diff)
    if len(hunks) != 1:
        return False
    start, count, line = int(hunks[0][0]), int(hunks[0][1] or 1), case["line"]
    return line in (start, start + 1) if count == 0 else start <= line < start + count


def tap(failed):
    return "\n".join("\n".join([f"not ok {k.split(chr(9))[1]}", *(f"# {x}" for x in v)]) for k, v in failed.items())


def grade(case, text):
    """Return (outcome, correction, correct). The guard decides. The audit only measures."""
    try:
        edit = models.proposal(text)
    except ValueError:
        return "format", models.correction("format"), False
    if not edit:
        return "abstained", None, False
    shown = context.excerpts(case["bug"], case["line"], hints=case["test"])
    if not job.exact_edit(case["bug"], edit) or not any(edit["old"] in t for _, t in shown):
        kind = "same" if edit["old"] == edit["new"] else "match"
        return kind, models.correction(kind), False
    candidate = case["bug"].replace(edit["old"], edit["new"], 1)
    if not one_run(case, candidate):
        return "scope", models.correction("scope"), False
    seen = [case["visible"], *case["controls"]]
    result, = corpus.run(case["tree"], [dict(path=case["path"], text=candidate)],
                         [*seen, *case["guard"], *case["audit"]])
    failed = {k: v for k, v in result.items() if v is not None}
    visible = {k: v for k, v in failed.items() if k.split("\t") in seen}
    if visible:
        return "tests", models.correction("tests", tap(visible)), False
    if any("\t".join(g) in failed for g in case["guard"]):
        return "guard", None, False
    return "accepted", None, not failed


def reviewed(spec, message, edit):
    """One verdict on a passing edit, with the shipped reviewer prompt."""
    with models.reviewing(spec) as ask:
        text, usage = ask(models.review(message, edit))
    return dict(models.verdict(text), usage=usage)


def solve(case, spec, follow_ups, unguarded=False):
    name = "\t".join(case["visible"])
    reason = next((x for x in case["diagnostic"] if "failed" in x and "in test file" not in x), case["diagnostic"][0])
    request = dict(issue=dict(path=case["path"], line=case["line"]), case=case["visible"][1],
                   expect=reason.strip(), test="exercise.bats")
    row = dict(id=case["id"], turns=[])
    started = time.monotonic()
    try:
        base, left, reviews = models.prompt(request, case["bug"], case["test"]), follow_ups, 0
        message = base + models.evidence(tap({name: case["diagnostic"]}))
        with models.conversation(spec) as ask:
            while True:
                text, usage = ask(message)
                turn = dict(outcome="ungraded", correct=False, usage=usage, text=text)
                row["turns"].append(turn)
                turn["outcome"], message, turn["correct"] = grade(case, text)
                if turn["outcome"] == "accepted" or (unguarded and turn["outcome"] == "guard"):
                    edit = models.proposal(text)
                    if row.get("kept") and edit == models.proposal(row["kept"]["text"]):
                        break
                    if spec.get("reviewer"):
                        turn["review"] = reviewed(spec, base, edit)
                        reviews += 1
                    row["kept"] = turn
                    if turn.get("review", {}).get("verdict") != "reject" or reviews == 2 or not follow_ups:
                        break
                    left, message = max(left, 1), models.objection(turn["review"])
                if message is None or not left:
                    break
                left -= 1
    except Exception as exc:  # Keep every paid answer already in the row.
        row["error"] = f"{type(exc).__name__}: {exc}"
    row["seconds"] = round(time.monotonic() - started, 1)
    return row


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("set", choices=("tuning", "held-out"))
    p.add_argument("--provider", choices=("codex", "claude"), default="codex")
    p.add_argument("--model", default="gpt-6.2-sol")
    p.add_argument("--follow-ups", type=int, choices=range(3), default=2)
    p.add_argument("--reviewer", help="model that reviews each passing edit, or none")
    p.add_argument("--without-guard", action="store_true", help="count a guard failure as an accepted, wrong edit")
    p.add_argument("--limit", type=int, help="use a fixed subset of this size")
    p.add_argument("--part", default="0/1", help="run one share of the set, such as 0/3")
    p.add_argument("--output", type=Path, required=True, help="new JSON Lines file for every answer")
    opts = p.parse_args()
    rows = [r for r in json.loads((corpus.HERE / "cases.json").read_text()) if r["set"] == opts.set]
    rows.sort(key=lambda r: hashlib.sha256(r["id"].encode()).hexdigest())
    part, parts = map(int, opts.part.split("/"))
    rows = rows[:opts.limit][part::parts]
    reviewer = {None: models.REVIEWERS[opts.provider], "none": None}.get(opts.reviewer, opts.reviewer)
    with tempfile.TemporaryDirectory(prefix="fi-mined-") as folder, opts.output.open("x") as out:
        cases = [corpus.load(r, folder) for r in rows]
        os.chdir(folder)
        cli = process.executable(opts.provider)
        store = models.codex_account(cli, folder)[1] if opts.provider == "codex" else "claude.ai"
        spec = dict(provider=opts.provider, model=opts.model, reviewer=reviewer, effort="medium", timeout_seconds=180,
                    host=dict(path=cli, store=store), scratch=folder, stop_file=str(Path(folder, "STOP")))
        with ThreadPoolExecutor(10) as pool:
            results = []
            for done in as_completed([pool.submit(solve, c, spec, opts.follow_ups, opts.without_guard) for c in cases]):
                results.append(done.result())
                out.write(json.dumps(results[-1]) + "\n")
                out.flush()
    complete = [r for r in results if "error" not in r]
    for row in results:
        if "error" in row:
            print(row["id"], row["error"])
    report(complete, len(rows))


def report(rows, planned):
    kept = [r["kept"] for r in rows if r.get("kept")]
    signed = [t for t in kept if t.get("review", {}).get("verdict") == "accept"]
    for name, group in (("passed the checks", kept), ("signed off by the reviewer", signed)):
        right = sum(t["correct"] for t in group)
        print(f"{name}: {right} right and {len(group) - right} wrong of {planned} bugs")
    asked = [t for r in rows for t in r["turns"]]
    for name, turns in (("repair", asked), ("review", [t["review"] for t in asked if t.get("review")])):
        print(f"{name}: {len(turns)} requests, input/cached/output {[sum(t['usage'][i] for t in turns) for i in range(3)]}")


if __name__ == "__main__":
    main()
