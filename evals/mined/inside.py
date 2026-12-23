"""Run named Bats cases for each source variant in an offline container. Reads one JSON job on stdin."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

QUIET = re.compile(r'\\([ \-"\'#&~<>=:,;@%!`/_])')


def suite(root, names, seconds):
    """Return {file<TAB>name: diagnostics}, or None for a pass. A missing case is a failure."""
    files, out = {}, {}
    for file, name in names:
        files.setdefault(file, []).append(name)
    env = dict(PATH=os.environ["PATH"], HOME=f"{root}-home", TMPDIR=f"{root}-tmp", LANG="C.UTF-8", TERM="dumb")

    def one(file, wanted):
        chosen = "^(" + "|".join(QUIET.sub(r"\1", re.escape(n)) for n in wanted) + ")$"
        out = {f"{file}\t{n}": ["did not run"] for n in wanted}
        try:
            text = subprocess.run(["bats", "--tap", "--filter", chosen, file], cwd=root, env=env,
                                  capture_output=True, text=True, errors="replace", timeout=seconds).stdout
        except subprocess.TimeoutExpired:
            return out
        key = None
        for line in text.splitlines():
            if match := re.match(r"(not ok|ok) \d+ (.*)$", line):
                key = f"{file}\t{match[2]}"
                out[key] = [] if match[1] == "not ok" else None
            elif line.startswith("# ") and out.get(key) is not None:
                out[key].append(line[2:])
        return out

    # A long file runs in several parts, each with its own time limit.
    parts = [(file, wanted[i:i + 20]) for file, wanted in files.items() for i in range(0, len(wanted), 20)]
    with ThreadPoolExecutor(6) as pool:
        for part in pool.map(lambda x: one(*x), parts):
            out.update(part)
    return out


def variant(job, index, source):
    root = Path(f"/tmp/v{index}")
    shutil.copytree("/tree", root, symlinks=True)
    for suffix in ("-home", "-tmp"):
        os.makedirs(f"{root}{suffix}")
    if source is not None:
        target = root / source["path"]
        target.chmod(0o755)
        target.write_text(source["text"])
    result = suite(root, job["names"], job.get("seconds", 45))
    for suffix in ("", "-home", "-tmp"):
        shutil.rmtree(f"{root}{suffix}", ignore_errors=True)
    return result


if __name__ == "__main__":
    os.makedirs("/tmp/home", exist_ok=True)
    request = json.load(sys.stdin)
    with ThreadPoolExecutor(request.get("workers", 1)) as pool:
        print(json.dumps(list(pool.map(lambda x: variant(request, *x), enumerate(request["variants"])))))
