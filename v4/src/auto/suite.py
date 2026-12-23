"""Run chosen tests of one file and write {name: null | {asserted, text}} as JSON."""
import json
import os
import sys
import traceback

report, file, *only = sys.argv[1:]
root = os.getcwd()
results = {}


def record(name, asserted=None, text=""):
    # Any failure of a parameter or subtest counts for the whole case.
    if asserted is None:
        results.setdefault(name, None)
    elif not results.get(name):
        lines = [x.replace(root + os.sep, "") for x in str(text).splitlines()]
        results[name] = dict(asserted=asserted, text=lines)


def inside(path):
    """A crash in the project's own code shows the bug. A crash in the test file does not."""
    path = os.path.realpath(path)
    return path.startswith(os.path.realpath(root) + os.sep) and path != os.path.realpath(file)


def with_pytest(pytest):
    class Watch:
        @pytest.hookimpl(hookwrapper=True)
        def pytest_runtest_makereport(self, item, call):
            result = (yield).get_result()
            name = ".".join(result.nodeid.split("::")[1:]).split("[")[0]
            if result.outcome != "failed":
                if result.when == "call" or result.outcome == "skipped":
                    record(name)
                return
            error = call.excinfo
            kinds = (AssertionError, pytest.fail.Exception)
            asserted = result.when == "call" and (
                error.errisinstance(kinds) or inside(str(error.traceback[-1].path)))
            record(name, bool(asserted), result.longreprtext)

    chosen = [f"{file}::{x.replace('.', '::')}" for x in only] or [file]
    pytest.main(["-q", "-p", "no:cacheprovider", "--tb=short", "--no-header", "-o", "addopts=", *chosen],
                plugins=[Watch()])


def with_unittest():
    import unittest

    def name(test):
        return f"{type(test).__name__}.{test._testMethodName}"

    class Watch(unittest.TestResult):
        def note(self, test, err):
            last = traceback.extract_tb(err[2])[-1].filename if err[2] else file
            asserted = issubclass(err[0], test.failureException) or inside(last)
            record(name(test), asserted, "".join(traceback.format_exception(*err)[-6:]))

        def addSuccess(self, test):
            record(name(test))

        def addSkip(self, test, reason):
            record(name(test))

        def addExpectedFailure(self, test, err):
            record(name(test))

        def addUnexpectedSuccess(self, test):
            record(name(test), True, "Unexpected success")

        def addFailure(self, test, err):
            self.note(test, err)

        def addError(self, test, err):
            if hasattr(test, "_testMethodName"):
                self.note(test, err)

        def addSubTest(self, test, subtest, err):
            if err:
                self.note(test, err)

    folder = top = os.path.dirname(os.path.abspath(file))
    while os.path.exists(os.path.join(top, "__init__.py")) and top != root:
        top = os.path.dirname(top)
    loader = unittest.TestLoader()
    suite = loader.discover(folder, os.path.basename(file), top)

    def each(node):
        for x in node:
            if isinstance(x, unittest.TestSuite):
                yield from each(x)
            else:
                yield x

    tests = [t for t in each(suite) if hasattr(t, "_testMethodName")]
    if loader.errors or any(type(t).__name__ == "_FailedTest" for t in tests):
        sys.exit("\n".join(loader.errors) or "The test file does not load.")
    unittest.TestSuite(t for t in tests if not only or name(t) in only).run(Watch())


sys.argv = [file]
sys.path.insert(0, root)
try:
    import pytest
except ImportError:
    with_unittest()
else:
    with_pytest(pytest)
with open(report, "w") as out:
    json.dump(results, out)
