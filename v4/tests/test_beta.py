"""Examples are synthetic. They test the counters, never the product claims."""
import json
import subprocess
import sys
from pathlib import Path
import unittest

from beta import score

WEEK = 7 * 86400
NOW = 3 * WEEK


def row(kind, n, **fields):
    return dict(kind=kind, id=f"case-{n}", host="codex", incidents=0, **fields)


def tracking(n):
    seeded = n < 100
    result = dict(complete=True, correct=seeded, wrong=0, duplicates=0)
    return row("tracking", n, matched=True, seeded=seeded, control=True,
               stable=result.copy(), preview=result.copy())


def fix(n):
    good = dict(result="landed", merged=NOW-WEEK, checked=NOW, holds=True,
                turns=[[80, 20, 20]], review_seconds=30, regressions=0)
    return row("fix", n, matched=True, stable=good, preview=dict(good, turns=[[35, 5, 15]]))


class Beta(unittest.TestCase):
    def test_no_data_means_no_claim(self):
        data = score([], NOW)
        self.assertIsNone(data["onboarding"]["meets_target"])
        for host in ("claude", "codex", "agy"):
            info = data[host]
            self.assertIsNone(info["tracking"]["meets_target"])
            self.assertIsNone(info["fixes"]["token_savings"])
            self.assertEqual(0, info["fixes"]["eligible"])

    def test_first_attempts_only_and_incidents_stay_visible(self):
        tests = [row("install", n, seconds=300, recovered=True, helped=False)
                 for n in range(10)]
        tests[-1]["helped"] = True
        tests[-1]["host"] = "agy"
        self.assertIsNone(score(tests, NOW)["onboarding"]["meets_target"])
        tests[3]["host"] = "claude"
        self.assertEqual(8, score(tests, NOW)["onboarding"]["by_host"]["codex"]["tested"])
        self.assertIsNone(score(tests[:-1], NOW)["onboarding"]["meets_target"])
        self.assertTrue(score(tests, NOW)["onboarding"]["meets_target"])
        tests[0]["seconds"] = 301
        tests[2]["incidents"] = 1
        self.assertEqual(8, score(tests, NOW)["onboarding"]["unaided"])
        self.assertFalse(score(tests, NOW)["onboarding"]["meets_target"])
        self.assertEqual(1, score(tests, NOW)["codex"]["incidents"])
        with self.assertRaises(ValueError):
            score(tests + [dict(tests[0], host="claude")], NOW)

    def test_precision_recall_control_and_hosts(self):
        tests = [tracking(n) for n in range(200)]
        def results():
            return score(tests, NOW)["codex"]["tracking"]
        self.assertIsNone(score(tests[1:], NOW)["codex"]["tracking"]["meets_target"])
        self.assertTrue(results()["meets_target"])
        tests[0]["preview"]["correct"] = False
        self.assertFalse(results()["meets_target"])  # Worse than stable despite 99% recall.
        tests[0]["stable"]["correct"] = False
        tests[-1]["preview"]["complete"] = tests[-1]["stable"]["complete"] = False
        self.assertFalse(results()["meets_target"])  # Disrupted the original task.
        tests[-1]["control"] = False
        self.assertTrue(results()["meets_target"])
        tests[-1]["stable"]["complete"] = True
        self.assertFalse(results()["meets_target"])
        tests[-2]["stable"]["complete"] = tests[-2]["control"] = False
        self.assertEqual(1, results()["lost_completions"])
        tests[-1]["preview"]["complete"] = True
        tests[-1]["preview"].update(wrong=2, duplicates=4)
        t = results()
        self.assertAlmostEqual(99/105, t["preview"]["precision"])
        self.assertEqual(.99, t["preview"]["recall"])
        self.assertFalse(t["meets_target"])
        tests[0]["host"] = "claude"
        self.assertIsNone(results()["meets_target"])

    def test_include_every_attempt_and_no_credit_for_early_followup(self):
        sample = fix(1)
        self.assertEqual(.5, score([sample], NOW)["codex"]["fixes"]["token_savings"])
        extra = dict(result="failed", turns=[[10, 10, 5], [30, 15, 5]],
                     review_seconds=3, regressions=1)
        bad = row("fix", 2, matched=True, stable=dict(extra, result="cancelled"), preview=extra)
        data = score([sample, bad], NOW)["codex"]["fixes"]
        self.assertAlmostEqual(1/3, data["token_savings"])
        self.assertFalse(data["halved_tokens"])
        self.assertEqual(2, data["eligible"])
        self.assertEqual(3, data["preview"]["turns"])
        self.assertEqual(1, data["preview"]["durable"])
        self.assertEqual(50, data["preview"]["durable_per_100"])
        self.assertEqual(1, data["preview"]["regressions"])
        self.assertEqual(33, data["preview"]["review_seconds"])
        self.assertEqual(30, data["preview"]["cache_reads"])
        extra["turns"][0] = None
        partial = score([sample, bad], NOW)["codex"]["fixes"]
        self.assertEqual(2, partial["preview"]["metered"])
        self.assertIsNone(partial["token_savings"])
        sample["preview"]["merged"] += 1
        pending = score([sample], NOW)["codex"]["fixes"]
        self.assertIsNone(pending["token_savings"])
        self.assertEqual(0, pending["preview"]["durable"])
        self.assertEqual(1, pending["preview"]["pending"])

    def test_unequal_yield_and_cancellations_before_a_model_call(self):
        extra = fix(2)
        extra["stable"] = dict(result="cancelled", turns=[], review_seconds=0, regressions=0)
        extra["preview"]["turns"] = [[55, 0, 15]]
        data = score([fix(1), extra], NOW)["codex"]["fixes"]
        self.assertEqual(1, data["stable"]["cancelled"])
        self.assertEqual(2, data["eligible"])
        self.assertEqual(60, data["preview"]["uncached_per_durable"])
        self.assertAlmostEqual(.4, data["token_savings"])

    def test_rounded_savings_do_not_decide_the_threshold(self):
        item = fix(1)
        item["stable"]["turns"] = [[2**53-1, 0, 2**53-1], [1, 0, 0]]
        item["preview"]["turns"] = [[2**53-1, 0, 1]]
        self.assertFalse(score([item], NOW)["codex"]["fixes"]["halved_tokens"])

    def test_missing_followup_reversion_and_skipped_work(self):
        item = fix(1)
        for checked, holds, name in [(None, None, "unknown"), (NOW-1, True, "unknown"),
                                     (NOW, False, "reverted")]:
            item["stable"].update(checked=checked, holds=holds)
            data = score([item], NOW)["codex"]["fixes"]
            self.assertEqual(1, data["stable"][name])
            self.assertIsNone(data["token_savings"])
        item["stable"] = dict(result="skipped", turns=[], review_seconds=0, regressions=0)
        data = score([item], NOW)["codex"]["fixes"]
        self.assertEqual(1, data["stable"]["skipped"])
        self.assertIsNone(data["token_savings"])

    def test_no_impossible_observations_or_duplicate_ids(self):
        for bad in (dict(matched=False), dict(incidents=True), dict(host="other"),
                    dict(id="private data"), dict(incident=1), dict(seeded=False)):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                score([dict(tracking(1), **bad)], NOW)
        for bad in (dict(turns=[]), dict(turns=[[1, 0, -1]]), dict(turns=[[True, 0, 1]]),
                    dict(checked=NOW+1), dict(checked=1), dict(holds="yes"), dict(result="durable")):
            item = fix(1)
            item["preview"].update(bad)
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                score([item], NOW)
        with self.assertRaises(ValueError):
            score([fix(1), fix(1)], NOW)

    def test_cli_emits_counts_only_and_rejects_ambiguous_json(self):
        cmd = [sys.executable, "-B", str(Path(__file__).with_name("beta.py"))]
        text = json.dumps(tracking(1))
        result = subprocess.run(cmd, input=text, text=True, capture_output=True, check=True)
        self.assertEqual(1, json.loads(result.stdout)["codex"]["tracking"]["seeded"])
        self.assertNotIn("case-1", result.stdout)
        for data in ('{"id":"private",' + text[1:], "private", "[]", text + "\n" + text):
            result = subprocess.run(cmd, input=data, text=True, capture_output=True)
            self.assertEqual(2, result.returncode)
            self.assertFalse(result.stdout)
            self.assertNotIn("private", result.stderr)
