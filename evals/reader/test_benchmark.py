import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from benchmark import compare, readers, summarize


class Benchmark(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.exe = self.root / "reader"
        self.write("echo '[]'")

    def write(self, body):
        self.exe.write_text("#!/bin/sh\n" + body + "\n")
        self.exe.chmod(0o700)

    def select(self):
        return readers([f"test={self.exe}"])

    def test_missing_duplicate_and_modified_reader_rejected(self):
        with self.assertRaises(ValueError):
            readers(["bad=/not/a/reader"])
        with self.assertRaises(ValueError):
            readers([f"a={self.exe}", f"b={self.exe}"])
        duplicate = self.root / "copy"
        duplicate.write_bytes(self.exe.read_bytes())
        duplicate.chmod(0o700)
        with self.assertRaises(ValueError):
            readers([f"a={self.exe}", f"b={duplicate}"])
        selected = self.select()
        self.write("echo '[]' # changed")
        with self.assertRaises(ValueError):
            list(compare(selected, ["0"], 1))

    def test_invalid_measurements_do_not_count(self):
        for body in ("exit 0", "echo '[]'; exit 3", "echo '[]'; echo bad >&2",
                     "echo '[]'; echo write >> docs/found-issues.md"):
            with self.subTest(body=body):
                self.write(body)
                with self.assertRaises(ValueError):
                    list(compare(self.select(), ["0"], 1))
        self.write("echo '[]'")
        with self.assertRaises(ValueError):
            list(compare(self.select(), ["1"], 1))

    def test_order_and_profiles(self):
        other = self.root / "another"
        log = self.root / "calls"
        self.write(f"printf 'a %s\\n' \"$HOME\" >> '{log}'\necho '[]'")
        other.write_text(self.exe.read_text().replace("a %", "b %"))
        other.chmod(0o700)
        results = list(compare(readers([f"a={self.exe}", f"b={other}"]), ["0"], 2))
        self.assertEqual(len(results), 4)
        calls = [line.split(" ", 1) for line in log.read_text().splitlines()]
        self.assertEqual("".join(i for i, _ in calls), "abbaababba")
        for name in ("a", "b"):
            homes = [h for i, h in calls if i == name]
            self.assertEqual(len(set(homes)), 3)
            self.assertEqual(homes[2:], [homes[2]] * 3)
            self.assertFalse(any(os.path.exists(h) for h in homes))
        for row in results:
            self.assertEqual(len(row["ms"]), 2)
            self.assertEqual(len(row["sha256"]), 64)
            self.assertGreater(row["median_ms"], 0)
            self.assertIsNone(row["p95_ms"])

    def test_no_made_up_tail_estimates(self):
        self.assertIsNone(summarize([1, 2])["p95_ms"])
        values = sorted(range(1, 21), reverse=True)
        self.assertEqual(summarize(values)["median_ms"], 10.5)
        self.assertEqual(summarize(values)["p95_ms"], 19)

    def test_large_mixed_keeps_absolute_line_numbers(self):
        from fixtures import mixed
        data, rows = mixed(repetitions=200)
        self.assertEqual(len(rows), 1000)
        self.assertEqual(rows[5]["line_no"], 17)
        self.assertEqual(rows[-1]["line_no"], 2800)
        self.assertEqual(data.splitlines()[-1].decode(), rows[-1]["raw"])
