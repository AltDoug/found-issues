# Fifty-three rebuilt bugs

Use this set to compare repair prompts, models and context choices for
the [4.0 pilot](../../v4/pilot/SUPERVISED.md). Each case takes a shipped
fix from this repository's history and undoes one hunk. The tests that
shipped with the fix then fail again. All cases are Bash.

Each case in [cases.json](cases.json) separates its tests by purpose.

- **Visible.** One failing test and up to two passing controls. The model
  sees these, their output and excerpts of the source file.
- **Guard.** Another failing test. It decides whether an edit is accepted.
  The model never sees it or its result.
- **Audit.** The remaining failing tests and some passing ones. They measure
  whether an accepted edit is right. They never influence a decision.

26 cases are for tuning and 27 are held out. The split follows a hash of
the commit, so one release never appears in both. Choose a design on
`tuning` and score it once on `held-out`.

## Check the cases without a model

You need Python 3.9+, Docker and a full clone. The build step downloads
packages. The checks run offline as an unprivileged user.

```bash
docker build -t fi-mined-evals evals/mined
python3 -B evals/mined/corpus.py 0/2
python3 -B evals/mined/corpus.py 1/2
```

Every bug must fail its visible and guard tests and pass its controls.
Every shipped fix must pass everything.

## Measure the current prompt

This makes real requests on your signed-in subscription, up to six per
case with the default reviewer. It ignores the pilot's daily limits.

```bash
python3 -B evals/mined/trial.py held-out --limit 4 --output ~/mined.jsonl
```

To run the built 4.0 program instead, from a one-line report to a tested
change, use `whole.py`. It removes the tests that shipped with the fix and
only uses them to grade the result. The reports are in
[reports.json](reports.json). A case takes three to eight requests and a few
minutes. The [pilot's](../../v4/pilot/SUPERVISED.md) settings do not apply.

```bash
bash v4/build.bash
python3 -B evals/mined/whole.py held-out --output ~/whole.jsonl
```

For `trial.py`, `accepted` means the visible tests, the guard and the one-change rule
passed. `correct` also needs the audit. Add `--reviewer none` to measure
the first model alone. Add `--without-guard` to see what the reviewer
catches when nobody wrote a second test. A guard failure then counts as
an accepted, wrong edit. Use `--part 0/2` and `--part 1/2` to run two
shares side by side. Read the
[results and limits](../../v4/TRIALS.md#fewer-tokens-and-more-verified-repairs)
before you compare numbers.
