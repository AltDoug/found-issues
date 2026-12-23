"""Run all tests here at the same time. Each one has a folder of its own.

    python3 -B v4/tests/run.py [part of a name]
"""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import sys
import time
import unittest


def cases(suite):
    for item in suite:
        yield from cases(item) if isinstance(item, unittest.TestSuite) else [item]


def run(test):
    result = unittest.TestResult()
    test.run(result)
    return test, result


if __name__ == "__main__":
    folder = Path(__file__).parent
    sys.path.insert(0, str(folder))
    found = unittest.defaultTestLoader.discover(str(folder))
    wanted = [test for test in cases(found) if all(part in test.id() for part in sys.argv[1:])]
    start = time.monotonic()
    with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as pool:
        done = list(pool.map(run, wanted))
    bad = 0
    for test, result in done:
        for _, trace in result.failures + result.errors:
            bad += 1
            print(f"\n{test.id()}\n{trace}")
        for _, why in result.skipped:
            print(f"skipped {test.id()}: {why}")
    print(f"{len(done)} tests in {time.monotonic() - start:.1f} s, {bad} failed")
    sys.exit(bool(bad) or not done)
