# Found Issues 4.0, step 2: fixing and checking

**Goal:** An issue goes from the list to a checked pull request with two helper agents.
The program decides the order, the session only starts the agents.

**Spec:** `docs/superpowers/specs/2026-12-22-found-issues-4-design.md`

## Decisions

- **The program says what comes next.** `fix start ID` answers with the agent, the model and the
  text for it. After each agent `fix next ID` looks at the branch and the verdict and answers with the
  following step. The skill only says: do what the answer says. So the order can't be skipped by accident.
- **Two copies.** The fix agent works in `.claude/worktrees/found-issues-ID`, the check agent gets its own at the
  commit it has to judge. That place is allowed in normal permission mode and hidden from `git status` through
  the clone's own exclude file.
- **State** is one small file per fix in the shared Git folder: stage, round, branch, answer, verdict.
  It expires after three hours without a step.
- **The verdict** is read from the check agent's last message by the hook that starts when this agent ends. The
  program stores it with the changed files and their contents (Git object names, without the list).
  Without that hook the session can pass on the verdict. The pull request then says that nobody confirmed it, and it
  never merges by itself.
- **Answers of the fix agent:** a commit, `GONE`, `ASK` or `BLOCKED`. `GONE` and `ASK` are checked too.
  After a pass the program closes the entry with the reason, or stores the question. `BLOCKED` frees the issue.
- **`fix ship`** compares the change with the one that passed, closes the entry in the branch, pushes, opens the
  pull request and, if everything on the list in the spec holds, switches on GitHub's own auto-merge.
  Without GitHub it shows the change and merges it into the current branch after `--apply`.
- Local folder names and anything that looks like a key stay out of the pull request.

## Review focus

1. The change is altered after the check: `ship` refuses.
2. Two sessions start the same issue: one wins, the other hears who has it.
3. The issue is only on an unmerged branch, or the cited code differs on the default branch: `start` says to wait.
4. No `gh`, not logged in, no remote, a push that is refused: nothing is lost, and the answer says what to do.
5. A session ends in the middle: after three hours the issue is free again and the copies are gone. A change that
   passed the check stays until the user decides.

## Files

`src/work.rs` (state, copies, fingerprint), `src/fix.rs` (start, next, stop, texts for the agents), `src/ship.rs` (closing,
pull request, auto-merge), `src/settings.rs` (all settings), `src/hook.rs` (end of an agent), `agents/fixer.md`,
`agents/checker.md`, `skills/fix.md`, `tests/test_fix.py` (with a stand-in for `gh`).

## What real sessions and the review changed

- Small projects, real bugs of this repository, Auto-fix in an open session and an email outside a project were tried
  with real agents and a stand-in for GitHub.
- A session that only read the list solved the bug by itself. `list` now ends with the command for the two agents.
- Auto-fix started a fix for something that the agents of another fix had noticed. Such findings, and a file that an
  unmerged fix already changes, now wait for the user.
- The shell of a session can stay in a copy. Commands there use the list of the project, so no entry disappears with
  the copy.
- The check agent ran whole test suites before and after a change. It now repeats only what fails.
- From the review: the published list is built from the one at the start, commit messages are as clean as the pull
  request, the default branch comes from the server, two automatic fixes can't start together, a verdict that the hook
  saw can't be replaced by the session, and Codex (no names for agents) never merges by itself.
