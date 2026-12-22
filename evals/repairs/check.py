"""Check the six historical fixtures against trusted local Git objects. No models."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def run(root, env, *cmd, data=b"", expected=0):
    p = subprocess.run(cmd, cwd=root, env=env, input=data, capture_output=True, timeout=45)
    if p.returncode != expected:
        raise ValueError(f"{cmd[0]} returned {p.returncode}: {p.stdout[:500]!r} {p.stderr[:200]!r}")
    return p.stdout


def suite(root, env, file, names, failure=None):
    output = run(root, env, "bats", "--tap", file, expected=int(failure is not None))
    lines = output.decode().splitlines()
    tests = [line for line in lines if not line.startswith("#")]
    expected = [f"1..{len(names)}"]
    for i, name in enumerate(names, 1):
        result = "not ok" if i == 1 and failure else "ok"
        expected.append(f"{result} {i} {name}")
    if tests != expected or (failure and "# " + failure not in lines):
        raise ValueError(f"{file}: unexpected report {lines[:10]}")


def check(row):
    base, ref, path = row["base"], row["ref"], row["source"]
    key = ref[:7]
    if not all(re.fullmatch("[0-9a-f]{40}", rev) for rev in (base, ref)):
        raise ValueError("expected full Git object IDs")
    if not re.fullmatch(r"lib/[a-z-]+\.sh", path):
        raise ValueError("expected one library file")
    with tempfile.TemporaryDirectory(prefix="repair check ") as tmp:
        home = Path(tmp).resolve()
        root = home / "project"
        root.mkdir()
        env = dict(PATH=os.environ["PATH"], HOME=str(home), TMPDIR=str(home),
                   GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null", GIT_NO_LAZY_FETCH="1",
                   GIT_TERMINAL_PROMPT="0", GIT_NO_REPLACE_OBJECTS="1", NO_COLOR="1",
                   FOUND_ISSUES_AUTOFIX="off", FOUND_ISSUES_SEGMENT_AUTOSYNC="off",
                   FOUND_ISSUES_AUTO_MIGRATE="off")
        repo = HERE.parents[1]
        parent = run(repo, env, "git", "rev-parse", ref + "^").decode().strip()
        if parent != base:
            raise ValueError(f"{key}: unexpected parent")
        archive = run(repo, env, "git", "archive", base, "--", "bin", "lib")
        run(root, env, "tar", "-xf", "-", data=archive)
        target = root / path
        if target.is_symlink() or not target.is_file():
            raise ValueError(f"{key}: expected a regular source file")
        focus, guard = key + "-focus.bats", key + "-guard.bats"
        for name in (focus, guard):
            shutil.copyfile(HERE / name, root / name)
        names = [row["case"], "positive control", "negative control"]
        suite(root, env, focus, names, row["expect"])
        target.write_bytes(run(repo, env, "git", "show", ref + ":" + path))
        suite(root, env, focus, names)
        guard_name, = re.findall(r'^@test "([^"]+)" \{$', (HERE / guard).read_text(), re.M)
        suite(root, env, guard, [guard_name])
        print(key, "reproduced once, both controls passed, reference passed all four checks")


if __name__ == "__main__":
    rows = json.loads((HERE / "cases.json").read_text())
    if len(rows) != 6 or len({r["ref"][:7] for r in rows}) != 6:
        raise ValueError("expected all six distinct cases")
    for case in rows:
        check(case)
