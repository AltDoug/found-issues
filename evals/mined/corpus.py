"""Rebuild real bugs by undoing one hunk of a shipped fix. Needs full Git history. No models."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
IMAGE = "fi-mined-evals"
SANDBOX = ["docker", "run", "--rm", "-i", "--init", "--network=none", "--cap-drop=ALL",
           "--security-opt=no-new-privileges", "--user=1000:1000", "--memory=2g", "--pids-limit=2000",
           "--tmpfs=/tmp:rw,exec,size=1200m,mode=1777", "-e", "HOME=/tmp/home"]


def git(*args):
    return subprocess.run(["git", *args], cwd=REPO, check=True, capture_output=True).stdout


def checkout(ref, folder):
    tree = Path(folder) / ref[:7]
    if not tree.exists():
        tree.mkdir(parents=True)
        subprocess.run(["tar", "-xf", "-", "-C", str(tree)], input=git("archive", ref), check=True)
    return tree


def run(tree, variants, names, *, workers=1, cpus="1.5", seconds=45):
    """Run the named tests on each variant. `seconds` limits each test file."""
    job = dict(variants=variants, names=names, workers=workers, seconds=seconds)
    mounts = ["-v", f"{tree}:/tree:ro", "-v", f"{HERE / 'inside.py'}:/inside.py:ro"]
    done = subprocess.run([*SANDBOX, f"--cpus={cpus}", *mounts, IMAGE, "timeout", str(2 * seconds + 20),
                           "python3", "-IB", "/inside.py"],
                          input=json.dumps(job), capture_output=True, text=True)
    if done.returncode:
        raise RuntimeError(done.stderr[-300:])
    return json.loads(done.stdout)


def exercise(text, names):
    """The file header plus the chosen Bats cases, in order. This is all the model sees of the tests."""
    head, cases, lines, i = [], {}, text.split("\n"), 0
    while i < len(lines):
        if match := re.match(r'@test "(.*)" \{$', lines[i]):
            end = lines.index("}", i)
            cases[match[1]] = "\n".join(lines[i:end + 1])
            i = end
        elif not cases:
            head.append(lines[i])
        i += 1
    return "\n\n".join(["\n".join(head).strip(), *(cases[name] for name in names)])


def load(case, folder):
    tree = checkout(case["ref"], folder)
    fixed = (tree / case["path"]).read_text()
    lines = fixed.split("\n")
    start, count = case["hunk"]
    bug = "\n".join([*lines[:start], *case["undo"], *lines[start + count:]])
    file, name = case["visible"]
    test = exercise((tree / file).read_text(), [name, *(n for _, n in case["controls"])])
    return dict(case, tree=tree, fixed=fixed, bug=bug, test=test)


def check(case):
    names = [case["visible"], *case["controls"], *case["guard"], *case["audit"]]
    good, bad = run(case["tree"], [dict(path=case["path"], text=case[k]) for k in ("fixed", "bug")], names, workers=2)
    failed = {k for k, v in bad.items() if v is not None}
    key = "\t".join
    return (not any(v is not None for v in good.values()) and key(case["visible"]) in failed
            and not any(key(c) in failed for c in case["controls"]) and any(key(g) in failed for g in case["guard"]))


if __name__ == "__main__":
    rows = json.loads((HERE / "cases.json").read_text())
    part, parts = map(int, (sys.argv[1] if len(sys.argv) > 1 else "0/1").split("/"))
    with tempfile.TemporaryDirectory(prefix="fi-mined-") as folder:
        chosen = [load(row, folder) for row in rows[part::parts]]
        with ThreadPoolExecutor(6) as pool:
            results = list(pool.map(check, chosen))
    for case, ok in zip(chosen, results):
        if not ok:
            print(case["id"], "no longer separates the bug from its fix")
    print(f"{sum(results)}/{len(results)} cases reproduce once and pass with the shipped fix")
    sys.exit(not all(results))
