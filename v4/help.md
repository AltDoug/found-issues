# Found Issues preview

Ask “What’s open in reader.py?” to see the relevant issues. Ask “Record that
failing test on line 4” to remember a defect in the project’s Markdown.
Ask “Prepare a patch for that issue” to review a change in an isolated copy.

The preview keeps your current model. The command line works offline without
a model. Conversations still use your host’s allowance. The preview starts
no background jobs, opens no pull requests and never merges or closes issues.

If your host offers effort levels, start with low for a focused lookup and
medium for one small, reproducible fix. Use the CLI directly to avoid any
model usage. Reserve high effort for difficult judgments you choose to
review. Get human review before broad or sensitive edits. The preview never
changes effort, starts another model or spends a second attempt for you.

## Using the preview

Use the single Found Issues skill on your host. In a terminal, run the
plugin’s own `bin/found-issues` from your checkout. A previously installed
command on your PATH may still point to 3.x.

- Run the command with no arguments for five issues. Add `list --page 2`
  to see more, or use `list --path src/reader.py` to focus on a file.
- Record only evidence you can share with everyone who can read the repo.
  Use a Git checkout and a real file and line. An example is
  `log 'src/reader.py:4 — expected three lines, read two without a final LF'`.
- Use `review 3` for the issue on ledger line 3, or `review next` to suggest
  one issue. Neither runs tests. Check the location and symptom first.
  A warning, missing ticket or changed checkout requires another look.
- Use `doctor` for local checks. On Codex, `doctor --codex` also looks for
  older user hooks. Review trust in `/hooks`. The skill works without hooks.

## One fix for review

Ask “Prepare one patch for the next ready issue.” The agent should confirm
the scope, the failure it expects and the checks you approve. The model and
effort stay under your control. A ticket ties the evidence to a checkout,
branch and commit. It grants no permissions and sets no spending cap.

**Only approve trusted code, edits and tests.** Tests run as your user and
can access your machine and network. A private copy protects against ordinary
worktree edits. Use an OS sandbox for stronger isolation.

The agent can use `fix --help` for the supported Python unittest and Bats
formats. The first check runs on the committed project. It must reproduce
one named failure with the expected diagnostic while a control passes. The
agent can then propose one small, contiguous change at the cited line.
The CLI replays the patch in scratch space, checks the original again and
tests the edit on a fresh copy. It returns a patch only if all the same
tests pass. Your checkout stays unchanged and the issue stays open.

If you have another committed test file, add `--guard tests/extra.bats`
or `--guard test_extra.py` on both runs. Use the same runner. Keep those
tests out of the proposal prompt. The CLI runs the guard only against
the candidate. It rejects empty or incomplete reports, repeated case
names, skips and failures. A guard can cover other examples of the bug.
Check the returned guard count. Only a command with `--guard` runs it.

For a review file, approve a private writable folder outside Git (0700)
and give its absolute path as `--scratch` on both runs. With `--edit`, add
`--patch /absolute/folder/review.patch` for a new file in that folder.
Use the returned `patch_file` to review the exact changes. A summary in
chat may omit lines. Without this option the JSON includes the full diff.

If the project lacks a test for the bug, ask to see one first. After you
approve its code, the agent can use `--regression` to run it separately.
The selected project checks must pass before and after the edit without
that file. Review the new test alongside the patch and decide whether to
keep both. Only the source change appears in the patch.

Review what the tests actually cover. Missing or skipped tests, broad work,
uncertain results and unsupported runners need human attention. Keep normal
review and full project CI before shipping.

## Keeping your work safe

Use `upgrade` to inspect 3.x jobs and recent PR references for this origin
in the selected local profile. Check earlier profiles and destinations
separately. When offered, `upgrade --track-only` remembers your
choice in local Git config for this clone and destination. It never grants
permission to start jobs, create PRs or merge. You can decide later.

Use a separate test profile and disposable checkout. Existing 3.x workers
can still run independently. The preview leaves them and their permissions
alone. Check outstanding jobs, PRs and merge settings before returning to
3.x. Removing this preview through your host leaves the issue ledger intact.
