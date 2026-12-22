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
from pilot import context, models, process  # noqa: E402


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
    count = case["bug"].count(edit["old"]) if edit["old"].strip() else 0
    shown = context.excerpts(case["bug"], case["line"], hints=case["test"])
    if edit["old"] == edit["new"] or count != 1 or not any(edit["old"] in t for _, t in shown):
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


def solve(case, spec, follow_ups):
    name = "\t".join(case["visible"])
    reason = next((x for x in case["diagnostic"] if "failed" in x and "in test file" not in x), case["diagnostic"][0])
    request = dict(issue=dict(path=case["path"], line=case["line"]), case=case["visible"][1],
                   expect=reason.strip(), test="exercise.bats")
    row = dict(id=case["id"], turns=[])
    started = time.monotonic()
    try:
        message = (models.prompt(request, case["bug"], case["test"])
                   + models.evidence(tap({name: case["diagnostic"]})))
        with models.conversation(spec) as ask:
            for _ in range(1 + follow_ups):
                text, usage = ask(message)
                row["turns"].append(dict(outcome="ungraded", correct=False, usage=usage, text=text))
                outcome, message, correct = grade(case, text)
                row["turns"][-1].update(outcome=outcome, correct=correct)
                if message is None:
                    break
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
    p.add_argument("--limit", type=int, help="use a fixed subset of this size")
    p.add_argument("--output", type=Path, required=True, help="new JSON Lines file for every answer")
    opts = p.parse_args()
    rows = [r for r in json.loads((corpus.HERE / "cases.json").read_text()) if r["set"] == opts.set]
    rows.sort(key=lambda r: hashlib.sha256(r["id"].encode()).hexdigest())
    with tempfile.TemporaryDirectory(prefix="fi-mined-") as folder, opts.output.open("x") as out:
        cases = [corpus.load(r, folder) for r in rows[:opts.limit]]
        os.chdir(folder)
        cli = process.executable(opts.provider)
        store = models.codex_account(cli, folder)[1] if opts.provider == "codex" else "claude.ai"
        spec = dict(provider=opts.provider, model=opts.model, effort="medium", timeout_seconds=180,
                    host=dict(path=cli, store=store), scratch=folder, stop_file=str(Path(folder, "STOP")))
        with ThreadPoolExecutor(10) as pool:
            results = []
            for done in as_completed([pool.submit(solve, c, spec, opts.follow_ups) for c in cases]):
                results.append(done.result())
                out.write(json.dumps(results[-1]) + "\n")
                out.flush()
    complete = [r for r in results if "error" not in r]
    for row in results:
        if "error" in row:
            print(row["id"], row["error"])
    for n in range(1, 2 + opts.follow_ups):
        last = [r["turns"][:n][-1] for r in complete]
        usage = [sum(t["usage"][i] for r in complete for t in r["turns"][:n]) for i in range(3)]
        good = sum(t["correct"] for t in last)
        print(f"up to {n} requests: {good}/{len(rows[:opts.limit])} correct, "
              f"{sum(t['outcome'] == 'accepted' for t in last)} accepted, input/cached/output {usage}, "
              f"{sum(usage) // max(1, good)} tokens per correct fix")


if __name__ == "__main__":
    main()
