# Fifty-three rebuilt bugs

Use this set to compare instructions and models for the agents that fix and
check issues in [4.0](../../docs/superpowers/specs/2026-12-22-found-issues-4-design.md).
Each case takes a shipped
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
