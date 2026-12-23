# Found Issues 4.0 development preview

Found Issues stays inside your coding assistant. Each plugin bundles a
small command-line program that reads and writes the project's Markdown.
You don't need to open another app or install Rust to use a built package.

This is an opt-in developer build for disposable checkouts. The marketplace
plugin, its settings and the [3.x CLI](../bin/found-issues) remain unchanged.
There is no 4.0 release or automatic upgrade.

For daily use alongside 3.x, [install the standalone command](RELEASE.md#try-fi4-locally).
Run `fi4` in a project to see five open issues. `fi4 upgrade` reports earlier
jobs. `fi4 review next` suggests a candidate. None of these starts a model.
After you agree, [`fi4 autofix run N`](#one-issue-one-pull-request) takes one
issue from the report to a pull request that you merge.
The [single repair pilot](pilot/README.md) can try one approved proposal.
The [supervised pilot](pilot/SUPERVISED.md) can check several projects
in one foreground run. It needs a private test for each issue and fresh
approval before using a subscription. Both leave local patches for review.

## Try a local archive

Choose the archive for your host and computer. The preview builder targets
Apple silicon macOS and x86-64 Linux. Use a trusted local build and compare
the archive to the separately approved SHA-256 before unpacking it into a
new directory. A checksum beside an unknown download does not establish its
source. Start with `INSTALL.md` in the extracted folder. The CLI example
needs Git, a shell and no account. It works without Cargo, Python or jq.

Keep the folder while using its local catalog. Use a separate test profile.
Claude Code exposes `/found-issues:inbox`, Codex exposes `$fi` and Antigravity
exposes `/found-issues`. The host and its trust settings determine whether
hooks run. Explicit actions work without them.

To **build** all three archives locally, use an absolute target directory.
Check the executable against your approved build before supplying its SHA-256.

```bash
export CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
python3 -B v4/distribute.py "$CARGO_TARGET_DIR/release/found-issues" "$approved_sha256" "$new_output"
```

The new output folder contains three archives and `SHA256SUMS`. Repeat builds
with the same toolchain and executable produce identical archives. Use
`--archive FILE` in the [host checks](#local-plugin-checks) to test the
actual archive against a reproduction from that build. Set `FI_PREVIEW`
to its absolute executable path if using a custom target directory.

## Upgrading from 3.x

Run `upgrade` in the checkout for an offline report. It checks the local
3.x queue and running jobs for the current origin. It includes worktree
references and the separate 14-day PR records that can exist even when
the ledger still looks open. Reports show counts and leave the records
untouched. `review next` skips covered files before ranking candidates.
A sweep, an unreadable record, a queue changing during inspection or
more than 256 records can hold patch preparation. Recording and recall
still work. Check earlier destinations, completed jobs, expired references
and the server's merge settings separately. Inspect workers before rollback.

The report only sees the selected local state folder. A fresh test home
can report zero while the original profile has active work. Check from
the profile that ran 3.x, or use the same absolute `FOUND_ISSUES_STATE_DIR`
for `upgrade`, `review` and `fix`. The default is
`$HOME/.claude/found-issues`. Nothing here stops a running worker.

When the 3.x opt-in is active, `upgrade --track-only` can remember
that you want tracking only. This explicit action writes one acknowledgement
to local Git config (`found-issues.v4tracking`). Linked worktrees share it.
A different clone, fetch address or push destination needs its own choice.
No choice grants permission to spend, run in the background, open a PR or
merge. Leaving it undecided keeps the same tracking defaults. The old
settings and workers are untouched and can still act under 3.x. No prompt
appears for a disabled opt-in, the Found Issues read-only policy or an uncertain
destination. Only an explicit request saves the choice.

## Try one issue

On macOS or Linux, use Rust 1.89+ with Cargo, rustfmt and Clippy, Python
3.9+ and Git. The initial build can download the locked dependencies. From
the repository root, run the following in a fresh shell.

```sh
set -eu
export CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/check.bash
fi_bin="$CARGO_TARGET_DIR/release/found-issues"
fi_bin="$(cd "$(dirname "$fi_bin")" && pwd -P)/found-issues"
demo="$(mktemp -d "${TMPDIR:-/tmp}/fi-demo.XXXXXX")"
(
  mkdir "$demo/project"
  cd "$demo/project"
  git init -q
  printf '%s\n' 'def rows(s):' '    return s.split("\n")[:-1]' > reader.py
  cat > test_rows.py <<'PY'
import unittest
from reader import rows

class Rows(unittest.TestCase):
    def test_last(self):
        if rows("A\nB\nC") != ["A", "B", "C"]:
            self.fail("last row missing")

    def test_preserve(self):
        self.assertEqual(rows("A\rB\n\n"), ["A\rB", ""])
PY
  git add reader.py test_rows.py
  git -c user.name=Example -c user.email=test@example.org commit -qm example
  "$fi_bin" doctor
  python3 -B -c 'from reader import rows; print(rows("A\nB\nC"))'
  "$fi_bin" log 'reader.py:2 — expected three rows without a final LF, read two'
  "$fi_bin" list --path reader.py
  "$fi_bin" review next > "$demo/review.json"
  ticket="$(python3 -c 'import json, sys; print(json.load(sys.stdin)["ticket"])' < "$demo/review.json")"
  check_rows() {
    "$fi_bin" fix "$ticket" --scratch "$demo" --case test_rows.Rows.test_last --expect 'last row missing' \
      "$@" -- python3 -B -m unittest -v test_rows
  }
  check_rows > "$demo/probe.json"
  python3 -c 'import json, sys; sys.exit(json.load(sys.stdin)["status"] != "reproduced")' < "$demo/probe.json"
  cat > "$demo/edit.json" <<'JSON'
{"old":"return s.split(\"\\n\")[:-1]","new":"parts = s.split(\"\\n\")\n    return parts[:-1] if not parts[-1] else parts"}
JSON
  check_rows --edit "$demo/edit.json" --patch "$demo/review.patch" > "$demo/result.json"
  python3 -c 'import json, sys; r = json.load(sys.stdin); sys.exit(r["status"] != "checks_passed" or r.get("patch_file") != sys.argv[1])' "$demo/review.patch" < "$demo/result.json"
  git apply --check "$demo/review.patch"
  cat "$demo/result.json"
  git diff --exit-code HEAD
)
```

The first record is on ledger line 3. Running the same log twice adds one
record. Review shows the committed revision and evidence for one candidate.
It never grants permission. Changing the source or staging a change blocks
the candidate. Keep the disposable directory for inspection or remove it
once done.

## One issue, one pull request

`autofix run N` needs no test and no prepared edit from you. Agree once per
clone, then start each run yourself.

```sh
fi4 autofix on            # Read the terms. Nothing starts.
fi4 autofix on --agree    # Accept them for this clone, destination and models.
fi4 autofix run 3 --trial # Everything except the branch and the pull request.
fi4 autofix run 3         # The issue on ledger line 3.
fi4 autofix off           # Also stops a run in progress.
```

1. **Tests first.** A model gets the report, parts of the cited file and
   parts of one test file. It writes two to five cases. The reported one has
   to fail at an assertion, twice, on the unchanged code. If the report leaves
   the right result open, the run ends with a question for you.
2. **The fix.** A second model edits the cited file. New cases for related
   problems stay hidden from it until its edit fails one. Up to nine existing
   test files that fit the report best run before and after the edit. The
   pull request names any that could not be compared.
3. **The attack.** The first model tries to break the change and has to prove
   an objection with a test that fails. A proven objection gets one correction.
   A doubt it cannot prove goes into the pull request for you to judge.
4. **The pull request.** Only a change without an open objection is pushed.
   Git writes the commit without touching your checkout, index or branches.
   It holds the fix, the new tests and the ledger entry marked fixed.

| Status | Meaning |
| --- | --- |
| `pull_request` | Open and waiting for you |
| `checks_passed` | The same result from a trial, as a local patch |
| `needs_review` | The new tests pass, but `reason` says what a person has to settle first. Local patch only |
| `not_fixed` | No edit passed. `reason` says why |
| `question` | The report needs a decision from you |
| `blocked` | It could not start, finish or publish. `reason` says why |

- **It never merges**, never starts on its own and never retries an issue
  that has a pull request. The default limit is three runs a day per clone.
  A 3.x permission does not carry over, and an active 3.x fixer has to be
  switched off first.
- **Tests run in a sandbox**, `sandbox-exec` on macOS and `bwrap` on Linux.
  They cannot use the network, read your home folder or change the checkout.
  Without a working sandbox the run stops. This is stronger than `fix`, which
  runs tests as your user.
- **It needs** Bats or Python tests, Codex or Claude Code with a subscription,
  and the GitHub CLI. It refuses API keys. Requests count toward your plan, and
  a provider can still charge for use beyond it if you allowed that there.
  Python packages have to be in the project's own `.venv`.
- **It edits one source file**, the one the report cites, and adds tests to one
  test file. A report that names the wrong file, or needs a change in several,
  ends without a fix.
- **The project's own checks run on GitHub** as for any other pull request.
  They then run tests that a model wrote. Look at what those checks can access.
- Records and patches stay in `$XDG_STATE_HOME/found-issues/autofix`, normally
  `~/.local/state/found-issues/autofix`, readable only by you.

See [how often it is right](TRIALS.md#from-the-report-to-a-pull-request)
before you rely on it.

## What runs

- **Local commands** share the [Rust reader](../evals/reader/README.md).
  A plain directory can read its own ledger. In a Git checkout the nearest
  ledger wins up to the worktree boundary. Source paths are relative to that
  ledger's project. New ledgers go in `docs/found-issues.md`.
- **Recording** checks Git policy, path and line, then locks and appends.
  Duplicate open or deferred observations stay put. Matching uses the
  project path without leading `./`, the first cited line and the full
  symptom. Path comparisons respect Git's `core.ignorecase` setting.
  Lookup and reminders use exact names when Git is unavailable.
  Full JSON keeps the original path. A different symptom at
  the same location stays distinct. Conflicts and unknown statuses block
  writes. Keep 3.x and manual writers out of the test checkout. The lock
  coordinates cooperating 4.x processes only.
- **Lookup** shows five open issues with actionable items first. Use
  `list --summary --path FILE` or `--page N` for more. Full JSON is for scripts.
  Unknown statuses are counted as warnings in summaries and omitted from
  full JSON. The preview accepts ledgers up to 32 MiB and UTF-8 source
  files up to 8 MiB. It refuses linked ledgers, common credential files and
  binary evidence. It cannot determine whether a description is safe to share.
- **Recall** sends a short rule at startup. On supported file events, hooks
  send counts only. Passive lookup skips ledgers over 4 MiB. Use the CLI
  for larger ledgers. A bounded cache under `$XDG_CACHE_HOME/found-issues/v4`
  (normally `~/.cache/found-issues/v4`) stores hashes and counts, never paths
  or descriptions. Slots can be reused. Cache loss or contention can skip
  or repeat a reminder. Explicit lookup works without any hook.
- **A requested patch** stays in the current session and an isolated copy.
  [The skill](skill.md) uses the same CLI for each host. You approve one
  attempt and a targeted suite. You still review the returned patch. `fix`
  itself never runs in the background, retries, closes, switches provider,
  publishes or merges.
- **A requested pull request** is the one path that starts other models and
  writes to GitHub. It is [off until you agree](#one-issue-one-pull-request).

## What the proof covers

This section is about `review` and `fix`.

**Run only trusted projects, tests, runners and proposals.** The test
process runs as your user with a fresh home and restricted environment.
It can still access the filesystem and network. Use a disposable OS
sandbox for isolation. Never take a test command from the ledger.

- `review next` checks up to 32 shortlisted entries, critical first. Use
  `review N` for an exact ledger line. Neither runs tests. The ticket binds
  the ledger path, record, line number, commit and branch. Linked work,
  duplicated reports, holds, known test and policy paths, and ambiguous
  scope need inspection. Filename checks cannot identify every test helper.
- `fix --help` describes trusted Python unittest and Bats commands. Give
  explicit modules or test files. Use the complete test ID and a specific
  assertion message. For Bats, give the exact test name and a full,
  unindented diagnostic line without the TAP `# ` prefix. Use a message
  emitted only on the intended assertion failure. TAP can include ordinary
  logs from setup in the same output. Include a passing control that would
  catch a tempting but incorrect fix.
- The CLI copies committed files under the ledger's project root from Git
  objects without a checkout. It excludes untracked changes and other
  local edits. Missing objects, submodules, links outside the snapshot,
  known sensitive files, more than 10,000 files or more than 64 MiB block
  the proof. Use plain UTF-8 text for the edited source and one unique
  replacement at the cited line. Keep the JSON file private and outside Git.
  The change must be contiguous. Before running tests with `--edit`, the CLI
  checks that applying the patch in scratch space produces the proposed bytes.
- A probe needs `reproduced`. With `--edit`, the CLI runs the original and
  candidate separately under the same worktree-family lock. It rejects
  skipped tests, changed test names, unexpected failures, changed tracked
  inputs, fixture failures, stale tickets and output over 512 KiB. The
  default timeout is 30 seconds per test invocation. Use `--timeout` for
  1 to 120 seconds. For an explicit Python filename, avoid same-named
  packages or compiled modules that could run in its place. Compare
  `before.cases_id` across runs to check that the same test names ran
  in the same order. The pilot checks this automatically.
- For additional coverage, approve a separate tracked `--guard FILE` for the
  same runner on both commands. Keep it out of the proposal. The candidate
  runs the guard alone in a fresh copy after the original suite turns green.
  Require a nonempty, complete pass with distinct names. Check the reported
  count against the expected cases. The guard can exercise other examples
  of the bug, so it need not pass on the original. With committed tests,
  each direct invocation stands alone. A command without `--guard` checks
  only its named tests. The pilot binds the guard to the approval.
- Inspect the JSON status. Exit zero means the CLI could report a result.
  Only `checks_passed` includes a Git-root-relative patch. The proof covers
  these checks on this commit. It cannot establish broader correctness,
  usage, merge state or a permanent fix. Normal review and CI still apply.

Use `--scratch DIR` on both commands when a sandbox restricts temporary
files. Choose an absolute path to an existing writable directory you own
outside Git (mode 0700). Its final component must be a real directory.
With permission, add `--patch /absolute/dir/review.patch`
on the edit run. The CLI saves the exact tested diff directly in that
directory and returns `patch_file` in place of inline patch text. Choose
a new `.patch` filename. Existing files and links are never replaced. If the host
refuses access, leave the issue open and report the step that failed.

### When the failing test is missing

Review and approve one new test before running it. Save that exact UTF-8
file (up to 64 KiB) and the edit in a private folder you own outside Git
(mode 0700, as created by `mktemp -d`). Use `--regression /absolute/test.py`
with a case such as `--case test_fi_regression.Rows.test_last`, or
`--regression /absolute/test.bats` with the exact Bats name. Give only
passing, committed controls after `--`. Each stage runs those first, then
runs the new test alone in a fresh copy as `test_fi_regression.py` or
`fi-regression.bats`. The timeout applies to each invocation.

For Python controls, use a top-level module or a package with committed
`__init__.py` files. For a new Bats case, print the expected message once
on the failing line. For example, with `--expect 'wrong output'`, use
`[[ "$output" == ok ]] || { echo "wrong output"; return 1; }`. A message
from setup alone can be misleading. Keep it out of fixture logs.

After `reproduced`, copy the returned `proof` value into the edit JSON
alongside `old` and `new`. Repeat the same check with `--edit`. The value
identifies the ticket, approved test bytes, expected failure, check
options and discovered test names. The edit itself is checked separately.
Changing the runner path or executable metadata also invalidates this
proof. Dependencies and the operating system are still trusted. The proof
grants no permissions. The CLI rechecks the original before trying the
edit. Review the new test separately and include it when landing the
source patch if appropriate.

## Local plugin checks

The optional [host test](tests/hosts.py) uses real local plugin managers
with temporary homes, a linked Git worktree, no remote and no model prompt.
Run only for installed clients. It also checks removal. For a round trip
append `--legacy PATH` pointing to a **trusted** extracted 3.16.1 runtime.
On Codex that variant runs the old hook installer and cleanup in the scratch
profile and checks that another hook survives. It requires the 3.x tools.

```sh
python3 -B v4/tests/hosts.py claude
python3 -B v4/tests/hosts.py codex
python3 -B v4/tests/hosts.py agy
```

Set `FI_PREVIEW` to the absolute executable path for a custom target directory.
To inspect a bundle, build with `bash v4/build.bash`, then run
`python3 -B v4/package.py HOST BINARY EXPECTED_SHA256 NEW_DIRECTORY`. Use
the digest from the trusted build. A local checksum identifies bytes. It
does not establish the publisher's identity. The executable must match the
target platform. No download or global settings edit occurs during staging.

| Host | Skill name in the bundle | Hooks to check |
| --- | --- | --- |
| Claude Code | `inbox` | Session start and successful file tools |
| Codex | `fi` | Session start and successful patches, subject to trust in `/hooks` |
| Gemini through Antigravity CLI | `found-issues` | Session start, file tools and the next invocation |

For fresh installs, upgrades and rollbacks on all three hosts, run the
[local validation checklist](BETA.md#install-upgrade-and-roll-back).
See [the installed help](help.md) and [test evidence](TRIALS.md). Do not
replace an active 3.x profile. Legacy Codex user hooks can outlive the
version they point to. Check with `doctor --codex`. Existing workers and
already armed merges can continue outside this preview. A 3.x rollback can
restore those permissions. A public switch needs migration, recovery,
separate repo and merge consent, and release packaging checks first.
