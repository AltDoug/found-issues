"""Run chosen tests of one file and write {name: null | {asserted, text}} as JSON.

Skipped tests and expected failures are left out. They show nothing about a change.
A test that is marked as a known failure and passes gets {known: true}. It fails the
run, and only a person should remove the mark."""
import importlib
import json
import os
import sys
import traceback

report, file, *only = sys.argv[1:]
root = os.path.realpath(os.getcwd())
results = {}


def record(name, asserted=None, text="", known=False):
    # Any failure of a parameter or subtest counts for the whole case.
    if asserted is None:
        results.setdefault(name, None)
    elif not results.get(name):
        lines = [x.replace(root + os.sep, "") for x in str(text).splitlines()]
        results[name] = dict(asserted=bool(asserted), text=lines, known=known)


def source(path):
    """Whether a file is the project's own code and not part of its tests."""
    path = os.path.realpath(path)
    if not path.startswith(root + os.sep) or path == os.path.realpath(file):
        return False
    *folders, name = os.path.relpath(path, root).split(os.sep)
    helper = name.startswith("test_") or name.endswith("_test.py") or name in ("conftest.py", "tests.py")
    return not helper and not {"test", "tests", ".venv", "venv"} & set(folders)


def shows_the_bug(kind, frames):
    """A crash that passed through the project's code counts like a failed check.

    A missing package or an error in the test itself does not."""
    return not issubclass(kind, ImportError) and any(map(source, frames))


def with_pytest(pytest):
    class Watch:
        @pytest.hookimpl(hookwrapper=True)
        def pytest_runtest_makereport(self, item, call):
            result = (yield).get_result()
            name = ".".join(result.nodeid.split("::")[1:]).split("[")[0]
            error = call.excinfo
            # A strict mark of pytest has no error here. One of unittest comes as this failure.
            gone = error and error.errisinstance(pytest.fail.Exception) and str(error.value) == "Unexpected success"
            if result.outcome == "failed" and (error is None or gone):
                return record(name, True, "This test is marked as a known failure, and it passes.", known=True)
            if result.outcome == "skipped" or hasattr(result, "wasxfail"):
                return
            if result.outcome == "passed":
                if result.when == "call":
                    record(name)
                return
            text = result.longreprtext
            checked = error.errisinstance((AssertionError, pytest.fail.Exception))
            checked = checked and "async def functions are not natively supported" not in text
            frames = [str(x.path) for x in error.traceback]
            record(name, result.when == "call" and (checked or shows_the_bug(error.type, frames)), text)

    chosen = [f"{file}::{x.replace('.', '::')}" for x in only] or [file]
    code = pytest.main(["-q", "-p", "no:cacheprovider", "--tb=short", "--no-header", "-o", "addopts=", *chosen],
                       plugins=[Watch()])
    if code not in (0, 1, 5):
        sys.exit("pytest could not run these tests.")


def with_unittest():
    import unittest

    def name(test):
        return f"{type(test).__name__}.{test._testMethodName}"

    class Watch(unittest.TestResult):
        def note(self, test, err):
            text = "".join(traceback.format_exception(*err)[-6:])
            if not hasattr(test, "_testMethodName"):  # The set-up or clean-up of a class or module.
                print(text)
                return record(str(test), False, text)
            checked = issubclass(err[0], test.failureException)
            frames = [x.filename for x in traceback.extract_tb(err[2])]
            record(name(test), checked or shows_the_bug(err[0], frames), text)

        def addSuccess(self, test):
            record(name(test))

        def addUnexpectedSuccess(self, test):
            record(name(test), True, "This test is marked as a known failure, and it passes.", known=True)

        def addFailure(self, test, err):
            self.note(test, err)

        def addError(self, test, err):
            self.note(test, err)

        def addSubTest(self, test, subtest, err):
            if err:
                self.note(test, err)

    top = os.path.dirname(os.path.realpath(file))
    while os.path.exists(os.path.join(top, "__init__.py")) and top != root:
        top = os.path.dirname(top)
    sys.path.insert(0, top)
    module = os.path.relpath(os.path.realpath(file), top)[:-3].replace(os.sep, ".")
    suite = unittest.defaultTestLoader.loadTestsFromModule(importlib.import_module(module))

    def each(node):
        for x in node:
            if isinstance(x, unittest.TestSuite):
                yield from each(x)
            else:
                yield x

    unittest.TestSuite(t for t in each(suite) if not only or name(t) in only).run(Watch())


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
