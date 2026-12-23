"""Run the built 4.0 program on rebuilt bugs, from the report to a tested change.

It gets a one-line report and never sees the tests that shipped with the fix.
Those only grade the result. Every request uses the signed-in subscription.
"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

import corpus

REPORTS = json.loads((corpus.HERE / "reports.json").read_text())
LEDGER_LINE = "3"
CASE = re.compile(r'@test "(.*)" \{$')
HEREDOC = re.compile(r"""(?:^|[^<])<<-?\s*[\\'"]?([A-Za-z_]\w*)""")


def without(text, names):
    """The test file as it was before the fix shipped."""
    kept, skipping, until = [], False, None
    for line in text.split("\n"):
        if match := not skipping and until is None and CASE.match(line):
            skipping = match[1] in names
        if not skipping:
            kept.append(line)
        if until is not None:
            until = None if line.lstrip("\t") == until else until
        elif line == "}":
            skipping = False
        elif (match := HEREDOC.search(line)) and re.search(rf"(?m)^\t*{match[1]}$", text):
            until = match[1]
    return "\n".join(kept)


def project(case, folder):
    """A Git project with the bug, one open issue and none of the tests that shipped with the fix."""
    root = Path(folder) / case["id"]
    shutil.copytree(case["tree"], root, symlinks=True)
    source, hidden = root / case["path"], {}
    source.write_text(case["bug"])
    for file, name in REPORTS[case["id"]]["hidden"]:
        hidden.setdefault(file, set()).add(name)
    for file, names in hidden.items():
        (root / file).write_text(without((root / file).read_text(), names))
    (root / "docs").mkdir(exist_ok=True)
    for old in root.glob("docs/found-issues*.md"):
        old.unlink()
    symptom = REPORTS[case["id"]]["symptom"]
    (root / "docs/found-issues.md").write_text(
        f"# Found issues\n\n- [open] 2026-12-01 {case['path']}:{case['line']} — {symptom}\n")
    for args in (["init", "-qb", "main"], ["add", "-Af"], ["commit", "-qm", "Bug"],
                 ["remote", "add", "origin", "https://github.com/example/mined.git"],
                 ["update-ref", "refs/remotes/origin/main", "HEAD"],
                 ["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]):
        subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.org", *args],
                       cwd=root, check=True, capture_output=True)
    return root


def grade(case, root, patch):
    """Run every test in the files that the shipped fix touched, on a copy that still has them.

    Leaves out the few that fail in this container even with the shipped fix."""
    subprocess.run(["git", "apply", "--whitespace=nowarn"], cwd=root, input=patch, text=True, check=True)
    about = REPORTS[case["id"]]
    names = [[file, m[1]] for file in about["files"] for line in (case["tree"] / file).read_text().split("\n")
             if (m := CASE.match(line)) and [file, m[1]] not in about["broken"]]
    change = dict(path=case["path"], text=(root / case["path"]).read_text())
    result, = corpus.run(case["tree"], [change], names, cpus="4", seconds=220)
    failed = [name for name in names if result["\t".join(name)] is not None]
    if not failed:
        return "right", []
    if any(name not in about["hidden"] for name in failed):
        return "breaks something", failed
    return "not fixed" if case["visible"] in failed else "misses a related case", failed


def solve(case, folder, options):
    started, state = time.monotonic(), Path(folder) / "state" / case["id"]
    row = dict(id=case["id"], status="error", grade=None)
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(XDG_STATE_HOME=str(state), FOUND_ISSUES_STATE_DIR=str(state / "3x"))
    try:
        root = project(case, folder)

        def program(*args):
            done = subprocess.run([str(options.binary), "autofix", *args], cwd=root, env=env,
                                  capture_output=True, text=True)
            if not done.stdout:
                raise RuntimeError(done.stderr[-300:])
            return done.stdout

        program("on", "--with", options.provider, "--agree")
        result = json.loads(program("run", LEDGER_LINE, "--trial"))
        row.update(status=result["status"], result=result)
        if result.get("patch_file"):
            row["patch"] = Path(result["patch_file"]).read_text()
            row["grade"], row["failed"] = grade(case, root, row["patch"])
    except (OSError, RuntimeError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        row["error"] = f"{type(error).__name__}: {error}"
    row["seconds"] = round(time.monotonic() - started, 1)
    return row


def report(rows):
    totals, requests = Counter(), 0
    for row in rows:
        result = row.get("result", {})
        requests += result.get("requests") or 0
        totals.update({k: v for k, v in (result.get("usage") or {}).items() if v})
    for (status, verdict), count in sorted(Counter((r["status"], r["grade"] or "-") for r in rows).items()):
        print(f"{count:3}  {status:14} {verdict}")
    seconds = sorted(row["seconds"] for row in rows)
    print(f"{requests} requests, tokens {dict(totals)}, median {seconds[len(seconds) // 2]} s, longest {seconds[-1]} s")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("set", choices=("tuning", "held-out", "all"))
    parser.add_argument("--binary", type=Path, default=corpus.REPO / "v4/target/release/found-issues")
    parser.add_argument("--provider", choices=("codex", "claude"), default="codex")
    parser.add_argument("--only", help="comma-separated case IDs")
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--output", type=Path, required=True, help="new .jsonl file outside the repository")
    options = parser.parse_args()
    options.binary = options.binary.resolve(strict=True)
    wanted = options.only.split(",") if options.only else None
    chosen = [row for row in json.loads((corpus.HERE / "cases.json").read_text())
              if options.set in ("all", row["set"]) and (not wanted or row["id"] in wanted)]
    if not chosen:
        parser.error("No case matches.")
    rows = []
    with options.output.open("x") as output, tempfile.TemporaryDirectory(prefix="fi-whole-") as folder:
        folder = os.path.realpath(folder)
        trees = Path(folder) / "trees"
        trees.mkdir()
        cases = [corpus.load(row, trees) for row in chosen]
        with ThreadPoolExecutor(options.workers) as pool:
            for done in as_completed([pool.submit(solve, case, folder, options) for case in cases]):
                rows.append(done.result())
                output.write(json.dumps(rows[-1]) + "\n")
                output.flush()
                print(len(rows), rows[-1]["id"], rows[-1]["status"], rows[-1]["grade"] or "", flush=True)
    report(rows)


if __name__ == "__main__":
    main()
