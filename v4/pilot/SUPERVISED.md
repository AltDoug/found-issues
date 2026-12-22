# Try the supervised auto-fixer

Run a foreground round from a trusted copy of this directory on macOS
or Linux. You choose which files have trustworthy checks. The pilot
matches open issues, reproduces failures, asks for at most one edit per
project and tests it in a fresh container. It saves a local patch only
when the original tests and an independent check pass.

**Nothing starts on installation.** Each paid round needs a new approval.
There is no timer, worker service, application of patches to your project,
ledger update, push, PR or merge. Existing 3.x workers run independently.
Inspect `fi4 upgrade` and stop conflicting work before using this pilot.

## Start without a model

Use Python 3.9+, Git and the matching [native preview CLI](../RELEASE.md#try-fi4-locally).
Use a trusted checkout on a branch. The source must match the committed
version, including the index. Other edits and new ledger entries can stay
in the checkout. Switch off 3.x auto-fix in each project. A held issue,
an ambiguous location, a pending PR or an unreadable checkout can block
selection. Review the reasons under `projects` in the scan.

Keep a private directory outside all Git repositories. Use mode 700 on
the directory and 600 on the files. Save a file named `checks.json`
there. Replace the example root with the absolute, canonical path to
your project. Paths in `source` are relative to that root.

```json
{
  "projects": [{
    "root": "/path/to/project",
    "checks": [{
      "source": "reader.py",
      "line": 4,
      "radius": 3,
      "test": "test_rows.py",
      "guard": "extra.py",
      "case": "test_rows.Rows.test_keep_unterminated_row",
      "expect": "['A', 'B'] != ['A', 'B', 'C']"
    }]
  }]
}
```

Place two different trusted Python unittest files or two Bats files
beside the manifest. Use simple filenames. The [example project](README.md#before-spending-anything)
contains `test_rows.py` and a separate `test_hidden.py` you can copy as
`extra.py`. The test needs one named assertion failure with the expected
diagnostic and at least one passing control. Use the guard for additional
inputs that can expose a partial fix. The tests must work with only the
selected file, one ledger entry, the two test files and dependencies
already present in the image. Review the tests as executable code.

List up to eight projects with up to 32 checks each, in priority order.
Omit `line` only when the path identifies a unique open report. `radius`
means the number of lines on each side of the cited line, from 0 to 16
(default 16). The source must be a regular UTF-8 file of at most 1 MiB.
Use a separate review for issues without suitable tests.

Start this Bash example at the Found Issues source root. Set `checks`
to the absolute path of your private manifest first.

```bash
pilot=(python3 -IB "$PWD/v4/pilot" supervised)
selection=(--file "$checks" --native "$HOME/.local/bin/fi4" --max-calls 1)
"${pilot[@]}" scan "${selection[@]}"
"${pilot[@]}" status
```

`scan` reads local metadata and source without starting Docker or a model.
A ready count tells you which checks can run. Use the [pilot prerequisites](README.md#before-spending-anything)
to set `linux_cli` and `image`. Both must already be local.

```bash
proof=(--linux "$linux_cli" --image "$image")
"${pilot[@]}" probe "${selection[@]}" "${proof[@]}"
```

`probe` runs the tests in a disposable Linux container with no network or
host mounts. It uses no provider, consumes no attempt and returns a nonzero
exit code if any selected failure fails to reproduce. You can repeat a
probe even when the call limit has been reached. It cannot reset the
limit. Each paid round repeats the check before making a call.

## Approve one round

```bash
provider=(--provider codex --model gpt-6.2-sol)
round=("${selection[@]}" "${proof[@]}" "${provider[@]}")
"${pilot[@]}" plan "${round[@]}"
```

The plan can contact the signed-in host to check account and capacity.
Use an available model on your subscription. Claude Code also supports
`--provider claude --model sonnet`. Both use medium effort. For Gemini
use the interactive Antigravity command. Keep the plan private.

Read **every** `cases[].prompt`. The pilot sends the relative path, line,
source excerpt, visible test, case and expected diagnostic. Ledger prose,
the rest of the checkout and the guard stay out of the pilot prompt.
Hosts can add their own instructions, skills and other context. The pilot
does no automatic redaction. Do not proceed if the provider should not
receive any of the text. A 12 KiB prompt cap does not cap host usage.

Only after review, enter the plan's `approval` value at the prompt.

```bash
read -r approval
"${pilot[@]}" run "${round[@]}" --approve "$approval"
```

An approval lasts 15 minutes, covers the exact round and is consumed
before the first check. Input, account, tool or policy drift can stop the
round. A blocked check or a confirmed failure to start the host consumes
the local attempt but no model call. A crash at launch or an interrupted
call can still use the subscription and counts against the limit.

- The default is one invocation. Increase `--max-calls` up to four in
  `selection` before scanning. Only one supervised round runs at a time.
- Over a rolling 24 hours, the local limit is four supervised calls and
  one per project. Worktrees of a clone and clones with identical remote
  configurations share a limit. Different state directories, machines
  or remote spellings can hide earlier work. Other tools have their own limits.
- Set `--stop-after-tokens 50000` in `selection` to stop starting calls
  once the last 24 hours reach that many reported tokens, including cache
  reads. A single call can exceed the threshold. Unknown usage stops new
  calls for the rest of that window. No dollar cap is guaranteed.
- A pending patch blocks more calls for the project. The same clone,
  source bytes, location and symptom share one attempt even after an
  unrelated commit. There are no automatic retries.

## Stop and review

Press Ctrl+C, or run `python3 -IB /absolute/path/to/v4/pilot supervised stop`
from another terminal. This also pauses the one-off pilot. Run `status`
to check the result. Use `resume` after the worker exits. It clears only
the pilot's own stop marker and starts no work.

`run` exits 0 when every selected proposal reaches review, 1 for a partial
or unsuccessful round and 2 for a launcher error. Inspect `status` after
any interruption. A worker that died while checking, requesting or
verifying is reported as interrupted when the operating system releases
its lock. An `incomplete_export` is an interrupted write. It blocks
further calls for that project until reviewed and marked `declined`.
Keep receipts in `~/.local/state/found-issues/pilot/`. They are private
and carry the local budget and duplicate history.

Read each `review.patch` and the before, after and guard counts. Rerun
the wider project suite independently. Passing this narrow proof says
nothing about other files, integration behavior or release readiness.
Use the full receipt ID from `status` and record the actual review time.

```bash
"${pilot[@]}" outcome "$id" declined --seconds 45
```

If the change lands separately, record that instead. Refresh the local
remote references first. For a project with remotes, check out the
default branch identified by `origin/HEAD`. For a local-only project,
use the original branch. Use the same clone, an absolute checkout root
and the full commit ID. The pilot checks local Git evidence, including
ancestry, the original parent file and the exact changed bytes and
executable permissions at the landing commit, in your checkout and
index, and at the fetched default branch tip.

```bash
"${pilot[@]}" outcome "$id" landed --root "$project" --commit "$sha" --seconds 90
"${pilot[@]}" status
```

After seven days from the observation, `due` lists receipts to revisit.
Rerun the tests and check for reopenings before recording `held` with
`--root "$project" --confirm-retested`. Mark a known regression with
`outcome "$id" regressed`. Time alone never certifies a fix. Later edits
to the same file can prevent exact verification. No hosted merge or CI
status is fetched, and the retest is your attestation.

`usage` lists fresh input including cache writes, cache reads, and output.
`tokens_per_durable_fix` uses fresh input plus output across all supervised
attempts. It stays null when usage or follow-up is incomplete or there
are no confirmed seven-day fixes.
