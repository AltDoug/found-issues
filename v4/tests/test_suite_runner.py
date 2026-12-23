"""What the Python test runner reports for each way a test can end."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

RUNNER = (Path(__file__).resolve().parents[1] / "src/auto/suite.py").read_text()
PYTEST = importlib.util.find_spec("pytest") is not None
if os.environ.get("FI_REQUIRE_PYTEST") and not PYTEST:
    raise SystemExit("pytest has to be installed on this machine.")
PRODUCT = "def broken():\n    return [][1]\n"
CLASSES = '''import unittest
from product import broken


class Ends(unittest.TestCase):
    def test_passes(self):
        pass

    def test_fails(self):
        self.assertEqual(1, 2)

    def test_crashes_in_the_project(self):
        broken()

    def test_crashes_in_the_test(self):
        [][1]

    def test_misses_a_package(self):
        import absent_package

    def test_one_part_fails(self):
        for x in (2, 1):
            with self.subTest(x=x):
                self.assertEqual(1, x)

    @unittest.skip("later")
    def test_skipped(self):
        pass

    @unittest.expectedFailure
    def test_known_failure(self):
        self.fail("known")

    @unittest.expectedFailure
    def test_known_failure_is_gone(self):
        pass


class Never(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        raise ValueError("no set-up")

    def test_never(self):
        pass


class After(unittest.TestCase):
    @classmethod
    def tearDownClass(cls):
        raise ValueError("no clean-up")

    def test_first(self):
        pass
'''
FUNCTIONS = '''import pytest


@pytest.mark.parametrize("x", [2, 1, 2])
def test_one_value_fails(x):
    assert x == 2


@pytest.mark.xfail(strict=True)
def test_strict_mark_is_old():
    pass


@pytest.mark.xfail
def test_loose_mark():
    pass


@pytest.fixture
def bad():
    raise ValueError("no fixture")


def test_fixture_fails(bad):
    pass


class TestMore:
    def test_raises(self):
        with pytest.raises(ValueError):
            pass
'''
ENDS = {"Ends.test_passes": "passed", "Ends.test_fails": "failed", "Ends.test_crashes_in_the_project": "failed",
        "Ends.test_crashes_in_the_test": "error", "Ends.test_misses_a_package": "error",
        "Ends.test_one_part_fails": "failed", "Ends.test_known_failure_is_gone": "known"}


class Runner(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        (self.root / "product.py").write_text(PRODUCT)

    def results(self, text, *only, pytest=False):
        (self.root / "test_it.py").write_text(text)
        report = self.root / "report.json"
        code = RUNNER if pytest else "import sys\nsys.modules['pytest'] = None\n" + RUNNER
        done = subprocess.run([sys.executable, "-B", "-c", code, str(report), "test_it.py", *only], cwd=self.root,
                              env={"PATH": os.environ["PATH"], "HOME": str(self.root)}, capture_output=True, text=True)
        if not report.exists():
            self.assertNotEqual(0, done.returncode)
            return None
        kinds = {True: "failed", False: "error"}
        return {name: "passed" if x is None else "known" if x["known"] else kinds[x["asserted"]]
                for name, x in json.loads(report.read_text()).items()}

    def test_unittest(self):
        found = self.results(CLASSES)
        self.assertEqual(ENDS | {"After.test_first": "passed"}, {k: v for k, v in found.items() if " " not in k})
        classes = {k.split(" ")[0]: v for k, v in found.items() if " " in k}
        self.assertEqual({"setUpClass": "error", "tearDownClass": "error"}, classes)
        self.assertEqual({"Ends.test_fails": "failed"}, self.results(CLASSES, "Ends.test_fails"))

    @unittest.skipUnless(PYTEST, "no pytest here")
    def test_pytest(self):
        self.assertEqual(ENDS | {"Never.test_never": "error", "After.test_first": "error"},
                         self.results(CLASSES, pytest=True))
        self.assertEqual({"test_one_value_fails": "failed", "test_strict_mark_is_old": "known",
                          "test_fixture_fails": "error", "TestMore.test_raises": "failed"},
                         self.results(FUNCTIONS, pytest=True))
        self.assertEqual({"TestMore.test_raises": "failed"},
                         self.results(FUNCTIONS, "TestMore.test_raises", pytest=True))

    def test_a_file_that_does_not_load_has_no_results(self):
        for pytest in (False, True)[:1 + PYTEST]:
            self.assertIsNone(self.results("import absent_package\n" + CLASSES, pytest=pytest))


if __name__ == "__main__":
    unittest.main()
