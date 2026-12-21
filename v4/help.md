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
- Use `review 3` to check the issue currently on ledger line 3. Confirm that
  the symptom still matches. A large fix or repeated size tags require a
  scope check first. A candidate needs a test that fails for the reported reason
  before the edit and passes afterward. A setup error or a skipped test
  leaves the fix unverified. The suggested effort and one-attempt limit
  guide the conversation. They grant no permissions or provider spending cap.
- Use `doctor` for local checks. On Codex, `doctor --codex` also looks for
  older user hooks. Review trust in `/hooks`. The skill works without hooks.

## Keeping your work safe

Use a separate test profile and disposable checkout. Existing 3.x workers
can still run independently. The preview leaves them and their permissions
alone. Check outstanding jobs, PRs and merge settings before returning to
3.x. Removing this preview through your host leaves the issue ledger intact.
