"""Measure whole commands on macOS and Linux. Emit one JSON line per verified cell."""
import argparse
from hashlib import sha256
import json
from math import ceil
import os
from pathlib import Path
import platform
import signal
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory, TemporaryFile
from time import perf_counter_ns

from fixtures import environment, mixed, simple, validate

CASES = ("0", "1", "200", "1000", "mixed", "mixed1000")


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def readers(specs):
    result = {}
    identities = set()
    for spec in specs:
        name, _, value = spec.partition("=")
        path = Path(value).resolve()
        if not name or name in result:
            raise ValueError(f"duplicate or unnamed reader: {spec}")
        if not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError(f"not executable: {path}")
        identity = digest(path)
        if identity in identities:
            raise ValueError(f"duplicate executable: {path}")
        identities.add(identity)
        result[name] = (path, identity)
    return result


def summarize(times):
    return {"ms": times, "median_ms": median(times),
            "p95_ms": sorted(times)[ceil(0.95 * len(times)) - 1] if len(times) >= 20 else None}


def timeout(_signal, _frame):
    raise TimeoutError("reader exceeded 180 seconds")


def measure(cmd, home, repo):
    """Use real files to avoid pipe backpressure and wait4 for per-command peak RSS."""
    with TemporaryFile() as out, TemporaryFile() as err:
        env = environment(home)
        previous = signal.signal(signal.SIGALRM, timeout)
        try:
            start = perf_counter_ns()
            with subprocess.Popen(cmd, cwd=repo, env=env, stdin=subprocess.DEVNULL,
                                  stdout=out, stderr=err, start_new_session=True) as proc:
                signal.alarm(180)
                try:
                    _, status, usage = os.wait4(proc.pid, 0)
                    elapsed = (perf_counter_ns() - start) / 1e6
                    proc.returncode = os.waitstatus_to_exitcode(status)
                except BaseException:
                    os.killpg(proc.pid, signal.SIGKILL)
                    raise
                finally:
                    signal.alarm(0)
        finally:
            signal.signal(signal.SIGALRM, previous)
        out.seek(0)
        err.seek(0)
        stderr = err.read()
        if proc.returncode or stderr:
            raise ValueError(f"{cmd} exited {proc.returncode}, stderr={stderr!r}")
        peak_bytes = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
        return elapsed, peak_bytes, out.read()


def batch(selected, case, profile, samples):
    args = ["list", "--json"]
    if case in ("mixed", "mixed1000"):
        data, expected = mixed(200 if case == "mixed1000" else 1)
        args.append("--status=all")
    else:
        data, expected = simple(int(case))
    times = {name: [] for name in selected}
    peak = dict.fromkeys(selected, 0)
    names = list(selected)
    with TemporaryDirectory(prefix="reader trial ") as folder:
        root = Path(folder)
        ledger = root / "repo/docs/found-issues.md"
        repo = ledger.parents[1]
        ledger.parent.mkdir(parents=True)
        (repo / ".git").mkdir()
        ledger.write_bytes(data)
        # Prime each warm profile once. Every invocation starts a new process.
        for i in range(-1 if profile == "warm" else 0, samples):
            offset = max(0, i) % len(names)
            for name in names[offset:] + names[:offset]:
                path, identity = selected[name]
                if digest(path) != identity:
                    raise ValueError(f"reader changed: {path}")
                key = 0 if profile == "warm" else i
                home = root / f"home-{names.index(name)}-{key}"
                home.mkdir(exist_ok=True)
                elapsed, memory, output = measure([path, *args], home, repo)
                validate(output, expected)
                if not ledger.is_file() or ledger.read_bytes() != data:
                    raise ValueError(f"{name} changed the ledger")
                if i >= 0:
                    times[name].append(elapsed)
                    peak[name] = max(peak[name], memory)
        for name, (path, identity) in selected.items():
            if digest(path) != identity:
                raise ValueError(f"reader changed: {path}")
            yield {"reader": name, "sha256": identity, "executable_bytes": path.stat().st_size,
                   "case": case, "fixture_sha256": sha256(data).hexdigest(),
                   "profile": profile, "peak_rss_bytes": peak[name],
                   "platform": platform.platform(), **summarize(times[name])}


def compare(selected, cases, samples):
    if not selected or not 1 <= samples <= 100:
        raise ValueError("select at least one reader and 1–100 samples")
    for case in cases:
        for profile in ("fresh", "warm"):
            yield from batch(selected, case, profile, samples)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reader", action="append", required=True, metavar="NAME=PATH")
    parser.add_argument("--samples", type=int, default=20)
    parser.add_argument("--cases", nargs="+", choices=CASES, default=CASES)
    args = parser.parse_args()
    for row in compare(readers(args.reader), args.cases, args.samples):
        print(json.dumps(row), flush=True)


if __name__ == "__main__":
    main()
