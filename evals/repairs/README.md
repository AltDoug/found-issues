# Six real repair cases

These are historical bugs in this repository. Use them to check a
verifier or a proposed fix. They cover parsing, selection, data
preservation, command arguments, statusline keys and failure streaks.
The sample is small and all six implementations use Bash.

## Check the reference behavior

In a trusted, full checkout with Git, tar, Python 3.9+, Bash, Bats and
jq, run `python3 -IB evals/repairs/check.py`. The check executes
historical project code in temporary directories. Use a disposable
environment without credentials. It needs no model, plugin, network
or working-tree changes. A shallow clone can lack the necessary objects.

For each row of [cases.json](cases.json), expect one named failure with
two passing controls at the parent. Replacing just the specified source
file with the one from the fixing commit must pass all three tests and
one additional guard. A guard can be a passing control at the parent.
The check rejects a missing case, a skip or a different failure.

## Evaluate a new proposal

1. Choose the eligible sample and freeze the plan before requesting any
   proposals. Use fresh copies of the parent revision's `bin` and `lib`
   in disposable, remote-free Git repositories. Copy `<ref>-focus.bats`
   as `exercise.bats` and `<ref>-guard.bats` as `guard.bats`, using the
   first seven characters of the fixing revision. Commit the fixture.
2. Record the failure at the designated source line. Use the [preview
   proof](../../v4/README.md#what-the-proof-covers) with the manifest's
   exact case and diagnostic, `--guard guard.bats` and
   `-- bats --tap exercise.bats`. Require `reproduced` before requesting
   an edit. Proposals see the symptom, at most 65 lines around the cited
   source and the focused tests. Withhold the guard, reference file,
   commit IDs and original regression. Do not run a model on this repo
   with the answers in view.
3. Recheck the same proposal and controls with the guard. Require
   `checks_passed`, all three focused cases and the independent case.
   Replay the patch in another fresh copy. Verify the exact changed bytes,
   original failing behavior, fixed behavior and unchanged original tree.
4. In isolation, run the historical test named by `holdout` from the
   fixing revision's `test` file on the original, candidate and reference
   implementations. Check the surrounding suite for regressions. Record
   every failed, skipped and inconclusive run, including baseline failures.
   Use the [repair criteria](../../v4/BETA.md#matched-tasks) for later merged outcomes.

The focused files preserve the original trial inputs. For example, the
visible failure-streak exercise uses a short command hint. The independent
guard also checks the full hint used by the historical release. The key
guard removes PATH tools and tests repeatability. It cannot prove that
a candidate uses only builtins. Review the source as well. These guards
were developed **after** the first proposals. See the
[trial limitations](../../v4/TRIALS.md#tracking-and-repair-experiments)
before interpreting the counts.
