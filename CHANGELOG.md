# Changelog

All notable changes to this project are documented here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning
follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [3.16.0] - 2026-12-20

### Added
- Auto-fix can use Gemini through Antigravity CLI (`agy`) for classification, editing and read-only verification. Each role records usage against optional token caps. T3's Antigravity bridge gets plain skill names and launches the session's own engine.
- Re-run `found-issues install-codex-hooks` and review the new entries in `/hooks` to enable Codex T3 PR annotations, sync after confirmed merges and one quiet reminder after edits. The Antigravity bridge also supports the reminder.
- Set `autofix.sweepTestCommand` for focused checks after each sweep entry. The full baseline and final checks remain mandatory.

### Fixed
- Handle plain-text Codex shell results and apply an explicit engine choice to the classifier at claim time. A malformed classification response no longer counts as a completed review.
- Respect pinned providers in Claude auto mode and mixed queues. A classifier attempt counts against the daily sweep limit even when it returns no usable tags.
- Dedicated auto-fix children skip the interactive rules and backlog on session start. File-open hooks use fewer subprocesses.
- Isolate the test harness from inherited Codex and Antigravity settings so a hook-launched baseline can test every provider.

## [3.15.0] - 2026-12-20

### Added
- **`found-issues autofix report`** shows completed jobs, fixes in merged PRs, blocked tests, failures, cancellations, missed launches and recorded usage over the last 30 days. Use `--days N` for a different window or `--all` for every repo on this machine. The report stays offline unless you pass `--check-prs` to check PRs without local merge confirmation on GitHub.

### Fixed
- Spot fixes recheck the ledger after waiting for a test slot, before retrying a failed suite and before spending another fixer or reviewer turn. A closed or superseded issue retires without a failure tag.
- Hitting the daily spot limit no longer strands a sweep. If a worktree disappears before a sweep gets a launcher, another checkout can evaluate its own ledger the same day. Cached baseline failures and entries superseded before baseline tests start spend no spot slot. A failed baseline is remembered for up to 24 hours, so a repaired test environment gets another chance even at the same commit.
- Session summaries call changes in PRs proposed fixes. The merge watcher checks GitHub's state before recording a merge. Older logs alone cannot confirm a merge. A fast watcher can no longer overwrite a job’s final result while recording a stop reason.
- Claude Code starts a ledger sync after a confirmed T3 merge in the same repository. When automatic annotations are off, the PR prompt includes `--pick`. The test fixtures isolate inherited Claude Code and Codex settings.

## [3.14.0] - 2026-12-20

A second command for the fixer, for a repo whose test command cannot run in the fixer's sandbox.

### Added
- **`autofix.fixerTestCommand`: a second command for the fixer, when the test command cannot run in its sandbox.** The headless Claude fixer runs the repo's test command inside a sandbox that holds no SSH key. A test command that sends the suite to another machine over SSH found no key there and fell back to running the whole suite on the spot, on every fixer run (measured 2026-12-20 in agent-config: "Permission denied (publickey...)" from inside the sandbox, six parallel test jobs on the laptop). With the setting, the fixer may run only that command (for example `bats`, with a test file appended) and is told never to run the test command itself; bash still proves every fix with the test command afterwards, outside the sandbox, as it always did. Unset, nothing changes. `autofix ready` shows the setting.

## [3.13.2] - 2026-12-12

The Codex Stop hook no longer blocks unless block mode is on.

### Fixed
- **The Codex Stop hook no longer blocks by default.** It blocked once per session on a tool-using turn and asked for the `<!-- found-issues-checked: ... -->` marker; the model's second message was usually only that line, so `codex exec -o <file>` and a delegating parent received the marker instead of the answer (measured 2026-12-12, Codex 0.177.3, about 20 sessions). Codex now follows the Claude Code rule (3.10.0): no block unless `FOUND_ISSUES_STOP_REMINDER=block` or `FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on`; `off` still turns the check off. Codex has no `UserPromptSubmit` hook registered, so it gets no quiet reminder in its place.

## [3.13.1] - 2026-11-29

An auto-fix PR no longer merges before its CI checks have started or finished.

### Fixed
- **The auto-fixer never arms `--auto`, and a green must be settled before it merges.** dougtv PR #317 merged 4 s before its two checks started, and #318 merged with both pending (2026-11-27): the repo runs CI on pull requests but requires no status checks on `main`, and `gh pr merge --auto` waits only for REQUIRED checks, so it merges at once when none are required or only non-required ones are pending. `ship` now always hands the PR to the `merge-when-green` watcher and never calls `gh pr merge --auto`; nothing in the code arms or re-arms it any more. The watcher merges only when the same head sha reads green on two looks in a row AND no GitHub Actions run for that sha is still queued or running, and it merges with `--match-head-commit <sha>`, so GitHub refuses the merge if the head moved. An empty check list used to count as "no CI" on two looks; right after a push the runs can simply not exist yet. It now counts only when the head has no workflow files under `.github/workflows` and no check suite, each answered explicitly (an empty list or HTTP 404); any other answer counts as "has CI" and the watcher keeps waiting, then gives up without merging ("has CI but no checks reported"). A guard watcher left by an older version for a PR it armed with `--auto` turns that off and carries on as the plain watcher (see the review round below).
- **The default wait is longer.** Without `--auto`, a repo with a slow suite depends on the watcher, so `FOUND_ISSUES_AUTOFIX_MERGE_POLLS` now defaults to `180` (three hours at the default 60 s) instead of `60`. Both settings stay overridable.
- **A repo with no CI merges again.** Every repo on the account carries a placeholder check suite from an installed app that never runs anything (live on `AltDoug/notebook` 2026-11-29: `total_count` 1, app `cloudflare-workers-and-pages`, status `queued`, conclusion `null`, `latest_check_runs_count` 0, and no `.github/workflows`). Only a suite with check runs counts as CI now.
- **A PR an older version armed with `--auto` is disarmed at once.** `merge-when-green --guard` turns the armed auto-merge off before its first look (and stops without merging if that fails), then watches like the plain watcher; the 300 s guard pause and the re-arm are gone. `found-issues autofix disarm-auto` lists this repo's open auto-fix PRs that still have auto-merge on, and `--apply` turns it off.
- **A refused merge no longer strands a good PR.** "Head branch was modified" resets the green count and keeps watching. When a watcher gives up for good, the reason is on the item (`merge_stop=`) and `found-issues autofix status` prints it ("merge watcher stopped"), besides the spawn log.
- A failed `gh run list` counts as busy, not idle; a read with no head sha never merges; one watcher per PR (the lock the guard had covers the plain watcher too).
- **`disarm-auto --apply` no longer strands the PRs it disarms.** After turning auto-merge off it starts a `merge-when-green` watcher for each PR, so each is merged once settled green. The per-PR lock now records a version token (`v2:<pid>`): a lock without it, left by an older version whose `--guard` watcher could sit on it for 24 h without ever merging, is taken over, and that old process is stopped only when its command line is a `merge-when-green` for this PR and repo. A pid counts as this PR's watcher only when its command line names `merge-when-green` and this PR number (and this repo), so a reused pid or another PR's watcher no longer blocks.
- **Refusals that clear on their own keep the watch going.** Besides "Head branch was modified": "Base branch was modified", "the base branch policy prohibits the merge", "Protected branch rules not configured" and "required status check" (matched case-insensitively) reset the green count and keep waiting, bounded by the poll limit; if the limit runs out, the stop reason says gh kept refusing and quotes it. Any other refusal still ends the watch.
- **The stop reason (`merge_stop=`) no longer races other item writers.** Item files are written through a dot-named temp file in the same folder, which no `done/*` / `running/*` glob (status, sweep, cost totals) can match; this was the cause of the flaky `tests/autofix-sweep.bats` 202/203 (a temp file vanished mid-read and was counted). The note looks in `done/` first, never recreates a `running/<id>` that moved away, stores the reason on one line, and is cleared when a later watcher merges the PR or sees it merged.
- `--guard` reads `autoMergeRequest` first and calls `--disable-auto` only when auto-merge is on; a PR without it no longer makes the watcher exit.

### Upgrade note
Open fix PRs armed by an older version: run `found-issues autofix disarm-auto --apply` in the repo (or `gh pr merge <N> --disable-auto --repo <owner/repo>` per PR). The `FOUND_ISSUES_AUTOFIX_GUARD_POLLS` and `_GUARD_SLEEP` settings no longer do anything.

### Known limits
- A repo whose workflows do not trigger on a given PR (for example workflows that run only on PRs into `main`, while the auto-fix PR targets another branch) reads as "has CI" with no checks: the watcher waits the full limit and stops with a visible reason (`merge_stop=CI but no checks reported after N looks`) instead of merging.
- A repo whose workflows never run on pull requests is no longer merged by the auto-fixer: the empty check list reads as "has CI", so it gives up instead of merging.
- CI that reports only commit statuses, with no check suite and no workflow files, is not recognised as CI: the head reads as "no CI" and can merge before such a status appears. This is a known gap.
- A repo with truly no CI (no workflow files, no check suite with runs) merges as before, after two empty looks.

## [3.13.0] - 2026-11-28

Auto-fix no longer piles its test runs up on one machine: one at a time across all repos, at lower CPU priority.

### Added
- **A machine-wide test slot** (`autofix.testSlot`, on by default). The repo lock was per repo, so auto-fix runs in different repos ran their whole suites side by side. On one Mac (2026-11-28) a vitest suite, a 3,176-test bats sweep and a self-hosted CI job overlapped: load average 45 on 14 cores, the CI job hit its 30-minute limit three times with no failing test, and four entries elsewhere were tagged `autofix-failed: tests fail after 2 attempts`. Every test run found-issues starts (base tests, fix loop, `autofix test`, `verify`, `ship`, `fix test`, `fix ship`, the `merge-when-green` rebuild) now takes one slot per user. The wait does not count against the run limit or the measured base time, keeps the repo lock fresh, and shows in the item log and `autofix status`. It is bounded and fails open: 7200 s for a background run, 300 s inside a harness tool call (which is killed at 10 minutes), `FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS` to change it. A slot whose holder died is taken over, and `autofix cancel` frees it or stops a waiting run before its tests start. Inside a tool call the 300 s is one budget for the whole call, so a red run and its re-run do not each wait it, and `/found-issues:fix` now gives `fix test` a 10-minute timeout. Where a holder could record no start time (Git Bash), its dead pid counts only after its heartbeat has also been silent for 120 s: `kill -0` there may not see a live process of another Windows session.
- **Lower CPU priority** (`autofix.niceness`, default 10, `0` = off). Test commands and the headless fixer, verifier and classifier run under `nice` where it exists, so CI jobs and your own sessions win. This also covers the tests a headless fixer runs itself, which do not take the slot.

## [3.12.1] - 2026-11-27

The rule for the `--decide` tag no longer sends an entry to the operator just because it has more than one valid fix.

### Changed
- **`--decide` is for a real choice, not for any entry with two possible fixes.** The session rules, the `log` command and the Codex `fi-log` skill said an entry "needs the operator's call" when there are "several valid fixes". An agent following that tagged a bug with one clearly better fix as a decision, and it waited for a person to pick the answer the agent had already recommended (operator, 2026-11-27: "why is this a decision for me? the answer here is obvious"). The session rules now say "no clear best fix" (same length as before: that text has a size budget). The `log` command and the Codex skill spell it out: several valid fixes **and no clear better one** is `--decide`; several valid fixes with a clear better one is `--fix`, with the pick named in `(suggested: ...)`. No code changed: the tags, the queue and `found-issues decide` work as before.

## [3.12.0] - 2026-11-27

A pull request opened with T3 Code's own tool now gets the same annotation suggestions as one opened with `gh pr create`.

### Added
- **The pull-request hook also fires after T3 Code's `pull_request_create` tool** (agent-config backlog, 2026-11-24). In a T3 Code thread a pull request is opened with the tool `mcp__t3-code__pull_request_create`, not with a `gh pr create` Bash call, so the hook never saw it and the agent had to remember `annotate-pr` by hand. `hooks/hooks.json` now sends that tool to `hooks/post-bash-dispatch.sh`, which reads the pull request URL from the tool's result (handed over as JSON text, as an object or as content blocks) and takes the same route as before: a line-matched entry gets a non-closing `(PR-auto: ...)` suggestion with its `--pick` command, other candidates are listed for judgment, `FOUND_ISSUES_AUTO_ANNOTATE=off` gives the prompt only, and a pull request in another repository is left alone. A result with no pull request URL (a failed create) does nothing, and so does a pull request opened on another machine through the tool's `environmentId`, because it comes from that machine's checkout. Claude Code only: the Codex hook installer registers Bash alone. Not covered: T3 Code's `pull_request_merge` tool starts no background sync (a `gh pr merge` call does); the next session start or `found-issues sync` closes the entry as before.

## [3.11.0] - 2026-10-29

A clone can be marked read-only, so no sync ever writes its ledger and its `git pull --ff-only` keeps working.

### Added
- **Read-only sync for pull-only clones** (ledger `lib/sync.sh:770`, operator decision 2026-10-29). 3.10.10 stopped one cause of ledger edits on a clone that only pulls; sync could still close merged-PR entries, tombstone, demote, wake deferred entries and, on an explicit run, auto-archive there, and any of those left an uncommitted edit that made git refuse the next `git pull --ff-only` (measured 2026-10-29: refused even when upstream had committed the byte-identical archive). `git config found-issues.readonly true` marks a clone read-only: every sync in it (SessionStart, statusline autosync, the post-merge hook, an explicit `found-issues sync`) becomes a dry run that prints what it would have done, headed `Read-only clone (found-issues.readonly) — nothing written.` `FOUND_ISSUES_READONLY=1` does the same from the environment; `FOUND_ISSUES_READONLY=0` overrides the git config for one command. Reads, counts and the SessionStart entry list are unchanged, and `found-issues doctor` lists the setting under Hook opt-outs. Commands someone runs on purpose (`log`, `resolve`, `archive`) still write.

## [3.10.10] - 2026-10-29

A clone that never fetched a commit no longer marks its `(commit:)` annotation stale, so sync stops dirtying pull-only clones.

### Fixed
- **A commit missing from this clone is no longer taken as gone** (agent-config ledger `docs/found-issues.md:1`). sync demoted `(commit: <sha>)` to `(commit-stale: <sha>)` whenever the SHA did not resolve locally. A pull-only clone that never fetched the branch a commit was made on (measured on a Windows box's agent-config clone: 4 entries citing `a46fa6b`, `e672651`, `d7e9245`) demoted refs the author's clone still resolved, so two clones of one ledger disagreed, and the uncommitted ledger edit made the box's next `git pull --ff-only` abort ("local changes would be overwritten"), again after every SessionStart sync. A SHA missing locally is now demoted only when the absence is evidence: the repo has no remote (unchanged), or GitHub answers that it has no such commit (`gh api repos/<o>/<r>/commits/<sha>` → HTTP 422, one call per SHA per run). A 404 (a repo the signed-in gh account cannot see), a failed lookup, or a non-GitHub remote leaves the annotation alone, as a shallow clone already did.

## [3.10.9] - 2026-10-27

A fix PR whose landing branch was merged but kept is moved to the default branch, instead of merging into a branch nothing reads any more.

### Fixed
- **A fix PR no longer merges into a landing branch that was merged and kept** (ledger `lib/autofix-ship.sh:658`). A fix cut from a session's branch opens its PR into that branch. 3.10.7 handled the case where the session's PR merges and the branch is deleted, because GitHub then moves the fix PR to the default branch on its own. With `delete_branch_on_merge` off the branch stays, GitHub moves nothing, and the fix PR merged into a branch that had already landed, so the fix never reached the default branch. merge-when-green (and the `--guard` watcher for an armed auto-merge) now checks the PR's base: when it was merged into the default branch by a PR from this repo and its tip is still exactly the head that merged, the PR is retargeted to the default branch (`retargeted to <default>` in the log). The retargeted PR still carries the landing branch's own commits, and its checks ran against that branch, so it is then always brought up to date with the default branch, even when GitHub reports no conflict: after a squash merge only the fix's own change is rebuilt there (the 3.10.7 rebuild now also reads this manual base change), otherwise the default branch is merged in; either way checks run again before it merges. A landing branch with commits after its merge is still in use and stays the base (sessions reuse their branch), and so does a protected branch (a kept `develop` or release branch). A retarget gh refuses stops the watch without merging, and the guard also turns the PR's auto-merge off so GitHub cannot merge it into the old branch; after a retarget the guard arms auto-merge again. A failed default-branch lookup is tried again on the next poll. The 3.10.7 rebuild also ignores a fork PR merged from a branch of the same name.
- **A sweep test no longer fails on SIGPIPE** (ledger `tests/autofix-sweep.bats:1067`). Test-only: `git log | grep -q` under `pipefail` could fail with status 141 when grep stopped at its first match; the log is now read into a variable first.

## [3.10.8] - 2026-10-27

A fix PR whose checks fail once on a CI hiccup gets its failed runs re-run once instead of stopping for good.

### Fixed
- **A one-off CI failure no longer strands a fix PR** (ledger `lib/autofix-ship.sh:511`). merge-when-green stopped at the first failed check with `checks failed — not merging`, and nothing re-ran it; the message reached only the auto-fix spawn log while the item's own log said `shipped`. On sayciao #320 the `supabase-legs` job failed pulling its images (`toomanyrequests: Data limit exceeded`) while every other check was green, and the PR sat open for days. Now a head that reads red on two polls in a row (one red read just after a push can still be the previous head, as the live test showed) gets one try at re-running that commit's failed GitHub Actions runs (`gh run rerun --failed`), and the watch goes on. While one of its runs is still going (a failed job whose sibling jobs still run has no result yet) the watch waits instead of judging; only the newest run of each workflow is re-run, so an older run that a concurrency group cancelled is left alone. For two minutes after the re-run a red read can still be the old result and is not counted (`FOUND_ISSUES_AUTOFIX_RERUN_SETTLE`, seconds). A second failure on the same head stops as before, now saying `checks failed again after a re-run`. A new head (the PR was updated) gets its own try. The `--guard` watcher for an armed auto-merge re-runs the same way, and a refused re-run is not retried on every poll. Checks that are not Actions runs, or a re-run gh refuses, stop as before. `FOUND_ISSUES_AUTOFIX_RERUN_CHECKS=off` turns re-runs off.

## [3.10.7] - 2026-10-26

A fix PR whose landing branch was squash-merged under it is rebuilt on the default branch and merges, instead of stopping for a person.

### Fixed
- **A fix PR is no longer stranded when its landing branch is squash-merged first** (ledger `lib/autofix-ship.sh:656`). A fix cut from a session's branch opens its PR into that branch. When the session's own PR is squash-merged and the branch deleted, GitHub retargets the fix PR to the default branch, where it still carries the session branch's whole pre-squash history (bruhsailer-helper #112: 54 files for a 2-file fix). Merging the base in then conflicted on the ledger with more than the PR's own annotation, and merge-when-green stopped with `needs a person`. It now reads GitHub's automatic base change, finds the merged PR of the old branch, and rebuilds only the fix PR's own change since it was cut as one commit on the default branch (the ledger keeps the base's version plus this PR's annotation), force-pushed with a lease; checks run again before it merges. A fix that no longer applies there, or a ledger change beyond the annotation, still stops for a person, now naming the squash merge.
- **The first-touch timing test is bounded by a bash-spawn baseline** (ledger `tests/first-touch.bats:136`, #285, fixed by auto-fix). Test-only: the 150-entry slow-path check measured against a fixed limit and failed on a loaded machine.

## [3.10.6] - 2026-10-22

An entry logged on a branch that changes only the ledger is fixed on the default branch, and a fixer's failure report now shows vitest and jest failures.

### Fixed
- **A fix no longer lands on a ledger-only branch** (ledger `lib/autofix-queue.sh:469`). An entry logged with `--fix` in its own PR, or on any branch whose only change against the default branch is `docs/found-issues.md` or its archive, queued an item whose landing branch was that branch: the fix started from it and aimed its PR at a branch deleted as soon as the ledger PR merged. When the landing branch's diff against the default branch touches only the ledger files, the fix now lands on the default branch and the claim log says `<branch> changes only the ledger; landing on <default>`. A branch with code changes, or no change at all, keeps its own base.
- **Vitest and jest failures reach the fixer** (ledger `lib/autofix-ship.sh:160`, #282, fixed by auto-fix). The "Failing tests:" report and the "re-running once" log line read only TAP, pytest, go and jest `FAIL` lines; the indented `× name 12ms` / `✕ name (5 ms)` lines vitest and jest print were missed, so a cosmo fixer saw only the last 20 lines of output.

## [3.10.5] - 2026-10-22

A base whose two test runs fail different tests counts as flaky, not red, so a flaky suite no longer blocks auto-fix on its branch.

### Fixed
- **Flaky base tests no longer block a branch** (ledger `lib/autofix-queue.sh:694`). The base suite already re-ran once on a failure; when both runs failed but named no failing test in common, the base was still recorded as known red for that commit, and every later item into the branch retired `tests fail at base` without running. On cosmo main two unit tests failed on the first run and one e2e test on the second. Now disjoint failures mean a flaky base: no red-base memo is written, the item goes ahead, its run log says `flaky base`, and a fix that then fails ends with `; base tests flaky` in its result. Failing test names are read from TAP, pytest, go test, jest and vitest output (cosmo prints only vitest's `× name 12ms` lines); a run that names no failing test still counts as red.

## [3.10.4] - 2026-10-21

A red base says when its branch is behind the default branch, the hint naming the test-command setting survives long commands, old red-base memos are pruned, and the once-a-day notices honor a pinned date.

### Fixed
- **A red base on a branch behind the default branch says so** (ledger `lib/autofix-queue.sh:640`, #276). When the landing branch is not the default branch and `origin/<default>` has commits it lacks, the result adds `landing branch is N commits behind origin/<default>; merge it in`. On cosmo every item retired `tests fail at base` for two days while main already fixed both failing tests.
- **The test-command hint is no longer clipped** (ledger `lib/autofix-queue.sh:1080`). Results are cut at 160 characters, so a guessed test chain longer than about 86 characters lost the `set found-issues.autofix.testCommand` part. The setting now comes first: `tests fail at base (set found-issues.autofix.testCommand; auto-detected: <cmd>)`.
- **Red-base memos of deleted or abandoned branches are pruned** (ledger `lib/autofix-queue.sh:621`). A branch's memo was removed only when that branch later ran green. Writing a memo now removes the ones nobody wrote or read for 14 days (`FI_AF_REDMEMO_DAYS`); a branch still red after that runs its suite once more.
- **Once-a-day notices honor `FOUND_ISSUES_TODAY`** (ledger `hooks/session-start.sh:291`). The statusline, missing-jq and Codex wiring notices keyed their daily marker on the wall clock only, so their tests failed when the two runs straddled midnight (seen in an auto-fix ship gate at 00:10). The markers now use the same pinned day as the ledger ages, and the tests pin it.

## [3.10.3] - 2026-10-16

`doctor` warns when a repo pins its toolchain but the auto-fix test command does not use it.

### Fixed
- **A pinned toolchain is no longer bypassed silently** (ledger `lib/autofix-queue.sh:612`). Auto-fix runs the test command on the PATH of the session that triggered it, so a repo pinned with mise or asdf could be tested with other Node or npm versions and read red at base only because of that session (seen on a repo pinned to npm 10 tested with npm 12). `doctor` now warns when the repo has `.mise.toml`, `mise.toml` or `.tool-versions` and the test command is not wrapped in `mise exec` or `asdf exec`, and prints the wrapped command to set. The `autofix.testCommand` docs say the same.

## [3.10.2] - 2026-10-14

The known-red base block tracks each landing branch and the configured test command, a red base under a guessed test command says so, and the last places that assumed a lowercase ledger are fixed.

### Fixed
- **The known-red memo is kept per landing branch** (ledger `lib/autofix-sweep.sh:159`). 3.10.1 kept one `base-red` file per repo, shared by spot fixes and sweeps on every branch, so a spot fix on a session branch could rewrite or clear it and lift a sweep's red-base block on main. Each landing branch now has its own memo; the 3.10.1 single file is ignored and removed on the next write.
- **Removing a configured `testCommand` lifts a red-base sweep block** (ledger `lib/autofix-sweep.sh:163`). The block's marker now records the configured command, so setting, changing or removing it unblocks the next sweep. Before, removing it (falling back to auto-detection) left sweeps blocked until the base commit moved.
- **The red-base remote check cannot hang on ssh** (ledger `lib/autofix-sweep.sh:170`). The `git ls-remote` that `log`, `tag`, `decide` and SessionStart sync run while a block is in effect now uses ssh `BatchMode=yes` and a 5-second connect timeout, unless `GIT_SSH_COMMAND`, `GIT_SSH` or `core.sshCommand` is set. If it fails, the local ref decides, as before.
- **A red base under a guessed test command says so** (ledger `lib/autofix-queue.sh:651`). With no `found-issues.autofix.testCommand` set, the result reads `tests fail at base (auto-detected: <cmd>; set found-issues.autofix.testCommand)`, so a repo whose guessed command skips a build step its CI runs is told what to configure. `autofix status` and the stuck streak still match it as a red base.
- **A nested differently-cased ledger resolves paths against its own package at session start** (ledger `hooks/first-touch.sh:51`, #164). The lean SessionStart render found the root of `Docs/Found-Issues.md` at the git toplevel, so in a monorepo package it showed real-file entries as pathless. The first-touch hook and the statusline cache already handled the recased ledger since 3.10.0; the 3.10.1 note saying they still assumed lowercase was wrong.
- **Auto-fix restores a differently-cased archive instead of deleting it** (ledger `lib/autofix-ship.sh:74`). Before shipping, the ledger reset checked and removed the literal `docs/found-issues-archive.md`; on a case-insensitive filesystem that deleted a tracked `Docs/found-issues-archive.md`, and the deletion was committed. It now restores the archive in the spelling git tracks.
- **`uninstall-statusline --target` stages its stripped copy beside the target** (ledger `lib/statusline-uninstall.sh:129`). It used `$TMPDIR` and then moved the file onto the target, a non-atomic copy when `$TMPDIR` is on another volume and a failure when `$TMPDIR` is unusable. The move is now a same-directory rename, and a failed move cleans up and exits 14.
- **Dead code removed** (ledger `lib/autofix-ship.sh:34`): `fi_af_ledger_paths` had no callers since 3.10.0.

## [3.10.1] - 2026-10-13

A differently-cased ledger counts as the ledger everywhere, sync stops probing held entries, and a sweep skipped at a known-red base keeps the day's slot.

### Fixed
- **A differently-cased docs ledger is the ledger in every hook and auto-fix path** (ledger `hooks/pre-commit.sh:27`, `hooks/format-enforcer.sh:66`, `lib/autofix-ship.sh:34`; follow-up to #164). 3.10.0 taught the lookup to find `Docs/Found-Issues.md` and similar, but several sites still matched only the literal `docs/found-issues.md`. The pre-commit format check now validates a staged differently-cased ledger. The Write/Edit format enforcer (including its fast gate and `apply_patch` hunks) matches the ledger case-insensitively. Auto-fix uses the ledger's real spelling when it annotates a PR branch, reads the base branch's ledger, allows a ledger-only merge conflict, and annotates in `fix ship`; the branch-delete guard does too, reading the same ledger file on the branch as on the default branch. A staged docs ledger in any case is validated ahead of a root `.found-issues.md`. A new `fi_docs_ledger_at_ref` resolves the ledger's tracked spelling at a git ref. The first-touch hook and statusline root still assume lowercase on a case-sensitive filesystem (logged as `hooks/first-touch.sh:51`).
- **sync stops probing entries that are already on hold** (ledger `lib/sync.sh:505`). An entry carrying a `(hold: ...)` marker, set by a human or added by sync to a critical entry, was probed like any other on every sync (a `gh` PR call, git history and tombstone checks) and then walked back. It now skips the closure probes: no git history or tombstone closure check, and a `gh` call only when it cites a PR, to demote one closed without merging. Renamed files are still followed. A critical (`[!]`) entry without a marker is unchanged from 3.10.0: it is probed, and only when a closure would have fired does it get the hold marker instead of closing. The `Held:` summary is unchanged.
- **A sweep stopped by the known-red memo keeps the day's sweep slot** (ledger `lib/autofix-sweep.sh:313`). When the base was already known red at its commit, the sweep ran no tests but still spent a daily slot, so a repo could burn every slot on skips and then could not sweep the same day after its base was fixed. A memo skip now records a red-at-base marker instead: no new sweep queues while the base is still red at that commit. The check asks the remote (one `git ls-remote`, only while a block is in effect), so a fix merged on GitHub unblocks the next trigger even before anything fetches; offline, the local ref decides. Changing a configured `testCommand` unblocks too. A base whose tests actually ran red still spends the slot, and spot fixes are unaffected.
- **FAQ: the end-of-turn check runs on Codex** (ledger `docs/faq.md:116`). It has since 2.10.0, reading the marker from Codex's `last_assistant_message`; the FAQ still listed it as a Claude-only gap.

## [3.10.0] - 2026-10-12

Critical entries wait for a human, the end-of-turn check goes quiet, and fixes for the issues reported by @jbelmana.

### Added
- **Held closures** (issues #161, #169; the hold from @jbelmana's PR #171, re-seated on current main). `sync` no longer auto-closes a critical (`[!]`) entry, or one carrying a `(hold: <reason>)` marker, by any automatic route (merged PR, landed commit, git-confirmed tombstone). The entry stays `[open]`, a critical one gains `(hold: needs human verify)` once, and `sync` prints `Held: N entries for human verification (NOT closed):` with each one. Close it with `found-issues resolve "<loc>" --verified review`, which also drops the hold; `resolve` with `ai` (its default) refuses a held entry (exit 2), so an agent cannot close what the hold reserves for a human. `found-issues tag "<loc>" --hold "<reason>"` puts any entry on hold and `--unhold` takes it off. `hold` is a recognised annotation key, so a held entry keeps its `(PR: ...)` and `(commit: ...)` annotations (the plain-text marker in #171 hid them from the parser). An auto-fix that finds a held or critical entry already fixed leaves it open the same way, and auto-fix never queues, sweeps or classifies a held entry, so a held entry costs no daily fixer run.

### Changed
- **The end-of-turn check is silent by default.** In a session that edited code, the Stop hook used to block once and ask for a `<!-- found-issues-checked: ... -->` marker, which Claude Code shows as a "Stop hook error" the user has to scroll past, and most of those blocks only bought a marker-only turn. Now every session gets the same silent reminder: it reaches the model with your next prompt, asks it to log anything it noticed out of scope, and asks for no reply marker. `FOUND_ISSUES_STOP_REMINDER=block` restores the visible block (`FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on` implies it); `off` still turns the check off. The injected rules say the marker is needed only when a block asks for it. Codex is unchanged.

### Fixed
- **A symlinked ledger stays a symlink** (#160). Ledger writes replaced the link with a regular file; they now resolve the link chain and write the target in place, with the temp file beside the target so the rename stays atomic.
- **A differently-cased ledger is found** (#164). `Docs/Found-Issues.md`, `docs/FOUND-ISSUES.md` and other casings are the ledger, with the exact-case name preferred, in the CLI, the statusline fast path and the first-touch hook; `log` no longer creates a second lowercase ledger next to one, and an auto-fix worktree reverts a differently-cased ledger before it ships.
- **`resolve --verified human` is read back** (#161). It wrote a token the parser ignored; `review` is now canonical and `human` is an alias for it.
- **The SessionStart statusline check parses a quoted path with spaces** (#165), using the same parser as `doctor` and `install-statusline` (3.6.2).
- **No `mktemp -t` left** (#174). The statusline install, uninstall and target code used it at 14 sites, which fails under a sandboxed macOS shell; temp files now go beside their target or in `${TMPDIR:-/tmp}`, and a test fails if `mktemp -t` comes back.
- **A commit in another repository no longer annotates this ledger** (#166). The PostToolUse hook decided by the command text and only caught a leading `cd`/`pushd`; it now reads the sha git printed and annotates only a commit that exists in the ledger's repo (that exact sha, not HEAD), and with no sha it follows the payload's `cwd`, `cd`/`pushd` and `git -C`. `git -C <this repo> commit` and `git -c k=v commit`, which never reached the annotator before, now do. A commit made in a linked worktree (which shares the object store but has its own ledger) is not annotated here.
- **`annotate-pr` says `--pick` is what closes, and a bare `N` follows the picked entry's repo** (#168). The usage and `--help` show `--pick` as the closing form. A bare PR number is looked up in the git repository that contains the picked entry's path (a `../sibling/` or absolute path) when that is not the ledger's repo; picks spanning repos, or a sibling with no GitHub origin, are refused with a hint to pass `org/repo#N`. A path inside a git submodule of the ledger repo counts as the ledger repo.
- **The Stop hook finds a marker anywhere in the current turn** (#167), not just in the last 8 KB of the transcript, so a verbose turn that wrote it early is not asked again. Only the assistant's own text counts: the literal string inside a tool result or a tool call's input (a `cat` of the rules, an edited fixture) no longer satisfies the check. Once a session has its reminder queued or delivered, the silent default exits before reading the transcript.

## [3.9.3] - 2026-10-12

Auto-fix runs a repo's tests on the caller's PATH.

### Fixed
- **The repo test command no longer runs the installed CLI ahead of the worktree's** (ledger `lib/autofix-engine.sh:80`). Every auto-fix child puts the plugin's own `bin` first on PATH so the fixer can call `found-issues`, and the test command inherited that order. In an auto-fix of found-issues itself, a test or hook script that finds `found-issues` via PATH (`session-start.sh` does) ran the installed release instead of the worktree's `bin/found-issues`, so a fix could look red or green depending on which version was installed. The test command (at base, after a fix, at sweep ship, retarget, readiness and `fix ship`) now runs on the PATH auto-fix was started with, also when a fixer calls `autofix test` from inside its own run (launcher B), where the plugin bin was already first; the fixer, verifier and classifier keep the plugin bin first.

## [3.9.2] - 2026-10-12

Auto-fix runs a repo's tests the way a developer would, without the session's project directory.

### Fixed
- **A hook-launched auto-fix run no longer runs the repo's tests against the main checkout** (ledger `tests/cli-list.bats:28`). A run started from a Claude Code hook inherited the session's `CLAUDE_PROJECT_DIR`, which points at the main checkout, not the fix worktree. found-issues' own `list` and `status` resolve the ledger from it before the current directory, so their tests read the real ledger: a base run of this repo went 46 red while main CI and local runs passed, and every item retired `stale: tests fail at base`. Every auto-fix child (the test command at base, post-fix, sweep ship, retarget, readiness and `fix ship`, and the fixer, verifier and classifier) now runs without `CLAUDE_PROJECT_DIR`, so a `found-issues` call inside the fix worktree reads that worktree's ledger. The test helpers unset it too, so the suite is hermetic when run from a hook.
- **`fix ship`'s gate limit no longer reaches the repo's tests.** `fix ship` sets `FOUND_ISSUES_AUTOFIX_TIMEOUT_SECS` for its own 60-min gate, and the test command inherited it, overriding the limit this repo's readiness and watchdog tests compute. The test command now runs without it, as it already ran without `FOUND_ISSUES_AUTOFIX_CHILD`; the watchdog still applies the limit.

## [3.9.1] - 2026-10-12

Sweeps get the superseded check: a sweep no longer ships a fix a live session already made.

### Fixed
- **A sweep no longer ships a fix a live session already made** (ledger `lib/autofix-sweep.sh:747`). 3.9.0 added the superseded check to spot runs only. A sweep now applies the same check, against the commit it was cut from, at three points. When an entry is handed to a fixer (launcher A's loop, launcher B's `autofix next`), an entry whose cited code changed on the landing branch is skipped without a paid fixer. Before an approved fix is committed, a change made while its fixer ran skips it. Before ship, a committed fix whose code changed since is dropped: the commit stack is rebuilt without its commit, a later commit that no longer applies without it goes too, and the rebuilt stack still faces the ship-time test run. A rebuilt stack that fails those tests ends `failed` with its branch kept, with no ship retries. Dropped entries show as `skipped` with the reason in the PR table, stay open in the ledger, and are not closed by the PR. A sweep whose every fix was dropped ends `stale` with no PR and still queues the next batch of a chain. Launcher B's other commands (`search`, `test`, `verify`, `release`, `brief`) never move past the entry a fixer is working on. A ship retry keeps its stack as it is.
- **A readiness timing test no longer fails on a loaded host.** "a base run that passed only on its re-run records one run's time" allowed at most 3 s for a 2 s run, and the full suite once recorded more. It now sleeps 3 s and asserts under 6 s (two runs would take 6+).

## [3.9.0] - 2026-10-12

Auto-fix readiness: auto-fix measures each repo's suite, sizes its own run limit from it, says when a repo cannot run it, and stops shipping fixes a live session already made.

### Added
- **The run limit follows the measured suite.** Every base test run records its result and time per repo. The watchdog for a run's tests and engine calls is now twice the measured suite (a run that finished, passing or red, rounded up to a minute; a pass on the flake re-run counts one run; a red run never lowers the measured time, since it can stop early), or twice the limit a timed-out suite hit, up to 120 min; `autofix.runTimeoutMin` is the floor. A week-old record still sizes the limit but no longer gates the queue. A growing suite no longer needs the limit raised by hand: kh2-midgar's went from 20 to 40 to 60 min that way while its suite grew past 42 min, and a fixer run timed out at 40 too. `FOUND_ISSUES_AUTOFIX_TIMEOUT_SECS` still pins it.
- **`found-issues autofix ready`** shows the test command, the last base run (passing time, red, or the limit it timed out at), the run limit and where it came from, and the verdict: ready, or waiting and why.
- **One "Auto-fix is waiting in this repo" line at session start.** A repo with auto-fix on and an open `(fix: ...)` entry that cannot run it now says so: no test command (with how to set one or switch auto-fix off there), or a suite that timed out at the longest limit it can get. Before, those entries waited silently, and 39 of a week's 157 items retired with "no test command". A red base keeps its STUCK line.

### Changed
- **A suite that timed out at its longest limit queues nothing.** A spot or sweep is not queued while the repo's last base run timed out at a limit the next run would not exceed (the 120-min cap, or a pinned `FOUND_ISSUES_AUTOFIX_TIMEOUT_SECS`); the log output says why. Raising `runTimeoutMin` or changing the test command lifts it, and the record expires after a week.

### Fixed
- **An auto-fix run no longer ships a fix a live session already made** (ledger `lib/autofix-ship.sh:206`, recommended variant). A spot run now checks whether the landing branch changed the cited code since the commit it was cut from, before the fixer starts and again at ship: a change within 3 lines of a cited `path:line`, a changed line naming a cited `path:name`, or any change to a cited bare path. Another entry's fix elsewhere in the same file does not count. If it did, the run retires `stale: superseded: <path> changed on <base> since <sha>`, and the entry stays open for a later run to re-check against the new base. Before, kh2-midgar#19 shipped a fix that `6cdefeb` had already made mid-run without annotating the ledger, so the 3.6.0 ledger check missed it. A topic entry (no file) is never superseded.

## [3.8.4] - 2026-10-11

Ledger fix batch 8: `autofix cancel` keeps a stopped run's unshipped commits, and a deeply nested repo root no longer wedges auto-fix.

### Fixed
- **`autofix cancel` no longer deletes a running item's verified commits.** Cancelling a claimed or running item used to remove its worktree and `branch -D` its `fi/autofix` or `fi/sweep` branch, so a sweep's paid, verified fixes were lost. A branch that holds commits past its base is now renamed to `fi/rescued/<id>`, the same rule the 3.8.2 reap uses for a crashed run. The branch is recorded on the item, `autofix status` shows it, and the cancel output names it. A branch with no commits of its own is still dropped (operator decision 2026-10-11).

- **A repo root longer than a file name no longer wedges auto-fix.** The statusline segment and stuck-marker files were named after the whole sanitized root path, so a deep worktree chain (over ~255 bytes) made the segment write fail with "File name too long"; under `set -e` that aborted the retire before the lock was released, `autofix cancel` exited 1, and every later claim said another run held the repo. A name over 200 bytes is now its first 150 characters plus a hash of the whole name; shorter roots keep their names.

## [3.8.3] - 2026-10-11

Ledger fix batch 7: `--pick` reaches entries cited by a name instead of a line number, and a timing test stops failing on hosted macOS.

### Fixed
- **`--pick` selects an entry whose location is `path:name`.** `annotate-commit` and `annotate-pr` (and so `fix ship`) could not pick an entry cited like `src/units/dev-telemetry/midgar_dev.lua:wm_check`: the parser keeps no path for a non-numeric suffix, so the entry was skipped before the pick was compared, and both the plain and the `<loc> — <fragment>` form reported "no [open] entry matches pick". The exact location text now matches such an entry, and sync closes it once the annotated commit or PR lands.
- **The first-touch slow-path timing test no longer times a `jq` spawn per call.** It built each hook payload inside the timed loop, so it measured jq plus the hook and failed the 50 ms bound on hosted macOS (post-merge run 38111232480). The payloads are now built before the clock starts, as in the two sibling timing tests, and the test prints its per-call time.

## [3.8.2] - 2026-10-11

Ledger fix batch 6: an old CLI on PATH no longer silences the annotation hook, a crashed run's unshipped fixes survive, and `fix ship` records what its test gate ran.

### Fixed
- **An older `found-issues` on PATH no longer silences auto-annotation.** When the CLI the post-bash hook resolves rejects `--hook-auto` (rc 2, version skew), the hook retries with the plugin's own CLI, and if that is missing too it shows the manual annotation prompt. Either way it names the stale CLI. Before, the `gh pr create` and `git commit` routes printed nothing.
- **A crashed auto-fix run keeps its unshipped commits.** When the reaper finds a dead run whose branch holds commits past its base (a sweep's verified fixes, never pushed), it renames the branch to `fi/rescued/<id>` instead of deleting it. The branch is recorded on the item and shown by `autofix status`, but never written into the shared ledger, since it exists only in that machine's checkout. If git refuses the rename, the branch is kept under its own name.
- **`fix ship` records what its test gate ran.** `fix ship`, `fix test` and launcher B's `autofix test` print the gate verdict with TAP counts (`tests: pass — N planned, X ok, Y not ok[, Z skipped]`), summed over every plan. `fix ship` also appends that line to the PR body it opens. Before, a passing gate printed nothing.

## [3.8.1] - 2026-10-11

Ledger fix batch 5: three follow-ups from the 3.8.0 review.

### Fixed
- **Auto-fix engine `auto` is resolved at launch.** With `found-issues.autofix.engine` unset or `auto`, a queued spot or sweep item now records `engine=auto` (and `engine_q=auto`) instead of the harness that queued it, so an item logged in Claude Code and drained by a Codex Stop hook runs on Codex, and the reverse. The engine a run resolved never pins the item: a requeued item goes back as `auto`, and a re-launch follows the draining harness again. An explicit `claude` or `codex` setting still wins, a sweep continuation keeps its chain's engine, and an invalid setting now warns when the item is queued. Items already queued before 3.8.1 keep the engine they recorded.
- **`config autofix false --global` keeps a stuck repo's warning.** The STUCK marker of a repo whose own `found-issues.autofix=true` keeps auto-fix on there is no longer wiped. The stuck file now records the repo's main worktree, and a marker whose repo config git cannot read is kept too. `found-issues autofix off`, the kill switch, still clears every marker.
- **`fix ship` takes repeated `--pick`.** Each flag is passed on to `annotate-pr` as its own pick, so a `"<loc> — <fragment>"` pick (two entries at one location) ships alongside plain picks. Before, only the last `--pick` counted, and a list holding a fragment pick annotated nothing. A comma list in one `--pick` still splits.

## [3.8.0] - 2026-10-10

Ledger fix batch 4: a stuck-repo marker for auto-fix (the reason this is a minor release), a conflict guard for armed auto-merge PRs, a louder and longer `fix ship`, and a sandbox fix that restores the fixer's command allowlist.

### Added
- **Auto-fix STUCK marker.** After 3 items in a row retire `stale: tests fail at base`, the statusline segment shows a red `🔧stuck` and the session-start auto-fix summary says so, with the first failing test names and the `found-issues.autofix.worktreeFiles` hint. Linked worktrees of a repo share one streak, and only a green base resets it (a cancel or a no-longer-eligible retire neither counts nor resets). It clears when the base suite is found green, on `found-issues autofix off` or `config autofix false`, and ignores a streak older than 7 days.
- **`autofix merge-when-green --guard`.** A fix PR whose auto-merge was armed now also gets a guard watcher (24 h by default, a look every 5 min: `FOUND_ISSUES_AUTOFIX_GUARD_POLLS` / `_GUARD_SLEEP`, one per PR, still watching through a failed check). It never merges itself; it only merges the base into the PR when the conflict is in the ledger alone, so the armed auto-merge can fire.

### Fixed
- **Security: sandboxed Claude fixers keep the allowlist.** With the Bash sandbox available, `dontAsk` auto-allowed every sandboxed Bash command, so the fixer's `--allowedTools` allowlist was not enforced (a live probe ran `touch`, `git commit` and `curl` with no denial). The sandbox settings now set `autoAllowBashIfSandboxed: false`; re-probed live, only the test command runs.
- **`fix ship`:** the test gate has its own 60-minute timeout (`FOUND_ISSUES_FIX_SHIP_TIMEOUT_SECS`, validated) instead of the 20-minute auto-fix watchdog, and prints the failing-tests report when it refuses. A pick that matches no entry now makes ship exit non-zero and names it, and a pick may be the entry's location exactly as written in the ledger.
- **Auto-fix verifier:** a verifier that hits its max-turns or budget limit is a reject, not an outage (no free re-run of the paid fixer, a sweep carries on). Only the watchdog (not a bare exit 124) counts as a timeout, for the verifier and the fixer. A fixer that hits its own run limit is a counted no-change attempt, not an outage.
- **Auto-fix hook:** the item's recorded engine wins over the session harness at launch; the Stop fallback shares one enabled/cap check with the CLI and forks less per Stop.
- **Auto-sweep:** busy files are listed once per claim (paths normalized, merge commits included) instead of 2-4 git calls per candidate; a failed fetch while cutting the worktree waits and requeues instead of failing (the failed cut's branch and directory are removed first, so the retry can succeed, and a continuation batch keeps its chain's base), and the daily slot is taken only after the worktree is cut; `skip_files` diffs ignore renames; an entry skipped for touching an earlier batch's file holds that file for the rest of the chain and is checked before the verifier is paid; the classifier offers not-yet-offered entries first.
- **Hooks:** the "could not find its lib" warnings of the branch-delete guard and the format enforcer reach the model as `additionalContext` instead of stderr.
- **Statusline:** a local-mode ledger nested under a repo-tracked home no longer inherits that repo's auto-fix wrench count.

## [3.7.0] - 2026-10-10

Ledger fix batch 3: auto-fix queue, hook and sweep hardening, a stricter sync closer, and a new `unannotate` verb (the reason this is a minor release).

### Added
- **`found-issues unannotate <match> <ref>`** (snapshot-guarded against concurrent ledger writes) strips one `(PR: …)`, `(PR-auto: …)`, `(commit: …)` or `(commit-auto: …)` marker from one `[open]` entry. It is the supported way to undo a wrong annotation; `defer`, `resolve` and the `defer` command docs now point at it instead of "edit the ledger by hand".
- **Sync prints a ready command per hook suggestion.** Each `(PR-auto:)` / `(commit-auto:)` awaiting confirmation gets its own `confirm:` (`annotate-pr` / `annotate-commit --force --pick`) and `reject:` (`unannotate`) line.

### Changed
- **The sync closer checks the commit touched the cited file.** A `(commit: <sha>)` on the default branch now closes its entry only when that commit changed the cited path (a directory matches any file under it, a glob by pattern, the pre-rename path counts). Otherwise the entry stays `[open]` and sync prints one line with the `unannotate` undo (or `resolve` when the fix landed in another file). Entries whose location git never tracked (topics) close as before.
- **Session start:** entries whose location is not a file path (`(host env, not repo code)`) leave the normal list and appear in a short, age-stamped "Environment notes" block (3 in standard mode, 5 in full), marked as untrusted data. Criticals and line-less file paths (including `Makefile`-style names) stay in the list.

### Fixed
- **Auto-fix hook:**
  - A marker re-printed for an item launched within the Stop grace no longer launches it again or sends a second nudge, and a marker for another repo's item is ignored.
  - Stop no longer spawns a run in a repo with `found-issues.autofix=false` or with today's spot cap already used.
  - An item queued from a `.claude/worktrees/<name>` checkout that was later removed no longer strands: it launches from the main checkout of the same repo, and that root is written back to the item.
- **Auto-fix queue:**
  - Recorded pids carry their start time (read in UTC, compared with 2 s of slack), so a reused pid is not mistaken for the run (reap, lock break, cancel).
  - A failed worktree add or fetch requeues the item up to 3 times, 15 minutes apart, before failing it, without spending a daily slot.
  - Spot and sweep claims move the item to `running/` before stamping it, so a cancel in between can no longer resurrect a cancelled item.
  - Breaking a stale lock is serialized, so two contenders cannot both break and retake it.
- **Auto-sweep:** a sweep retired for "no test command" is not requeued again the same day; an entry retagged or resolved since the sweep was claimed is skipped; the ledger annotation is retried when the ledger changed under it.
- **Sync / mode detection:** an empty or half-written mode cache is re-detected instead of trusted for an hour, and written atomically. Sync warns when `(PR: …)` entries cannot close because the GitHub repo does not resolve, and `doctor` warns on `git` mode with a remote present.
- **Codex:** `install-codex-hooks` refuses to report success when a hook script is missing from the install.
- **PR annotation hook** uses the CLI's own `fi_repo_id` (now `lib/repo-id.sh`) to decide whether a `gh pr create` URL is this repo.
- **Tests:** 42 mid-test bare `!` assertions (which assert nothing in bats) now use `|| false`, with a guard test.

## [3.6.2] - 2026-10-10

A ledger fix batch: 33 open entries (each re-checked against the current code first) plus one found while fixing them, each fixed with a regression test.

### Fixed
- **Auto-archive can no longer lose entries.** A failed write to `found-issues-archive.md` (an unwritable file, a full disk) was not checked. Under `sync`'s auto-archive, the closed entries were still removed from the active ledger. Archive now stops before touching the ledger, and `sync` reports a failed auto-archive on stderr instead of hiding it.
- **Ledger lookups stop at the repo root.** A repo or submodule with no ledger used to find, and annotate, a ledger in a parent directory. Outside git, the search still walks up.
- **Status counts read only the annotation tail.** An entry whose text merely mentions `(PR: o/r#9)`, `(decide: …)` or `(PR-closed: …)` is no longer counted as in a PR, as a decision, or as stale. The auto-fix wrench count now also shows for a ledger nested in a package directory.
- **`gh pr create` in another repo** no longer annotates this repo's entries with that PR's number.
- **Sync:** a rename whose new path contains `&` is applied literally, and closing or renaming an entry in a CRLF ledger no longer leaves a stray CR in the middle of the line.
- **Statusline:** `install-statusline` puts its block above a trailing `exit` or `exec` line instead of after it, where it would never run. The doctor runtime probe now checks that the found-issues segment itself is in the output, not just that some output appeared. Both `doctor` and the probe read a quoted or `$HOME`-based statusline path correctly, and warn when that path is not a file instead of silently checking the default script. The file mode is read only when it looks like an octal mode, since GNU `stat -f` can succeed with garbage.
- **Codex:** `uninstall` now names the hooks that `install-codex-hooks` wrote and the two commands that remove them from Codex. It leaves them wired, since this is also the Claude Code uninstall path and a Codex install may be staying. A corrupt `hooks.json` now gets the "leaving it untouched" message instead of a raw jq error.
- **Auto-fix queue:**
  - A crashed or requeued item starts its fix attempts over, so its first verifier reject no longer fails it at once. A ship retry keeps its approved tree.
  - A failed `git ls-remote` (network, auth) no longer counts as "branch gone", which resolved the landing branch to the default branch.
  - A lock whose age can't be read is retried instead of broken.
  - The engine child's process group is cleared once the child exits, so a later cancel can't signal a reused group.
  - A sweep retired as "nothing fixable now" or "no test command" says why.
- **Auto-fix summary:**
  - An empty stamp file no longer aborts the session-start summary.
  - An item finishing during the scan is shown at the next session, once, even when it finished in the same second as the last one shown.
  - Old `done/` items are skipped without being read, using one `stat` call for the whole directory.
  - A sweep that fixed several entries counts each of them.
  - A repo auto-fix has never touched gets no state directories.
- **Smaller fixes:**
  - `decide <location>` matches only entries that carry a question, and an exact location wins, so `a.py:3` never answers the question on `a.py:30`.
  - A `PR #N` inside tag text is written as `PR N`, so the pre-commit hook accepts it.
  - A hand-edited unpadded `until: date:2026-9-1` compares as a date.
  - `config <key> <value> --global` notes when this repo's own value overrides it.
  - `doctor` lists every hook opt-out variable.
  - The `help` columns line up.
  - The FAQ describes what SessionStart actually injects.
- **Tests:** the TERM test no longer flakes when another suite runs, and two `sweep-b` assertions now fail on bash 3.2 when they should.

## [3.6.1] - 2026-10-10

### Fixed
- **A fix PR that conflicts only in the ledger now merges.** Fix PRs cut from the same base each annotate an entry in `docs/found-issues.md`. Once one merges, the next one's annotation conflicts with it on an adjacent line. `merge-when-green` then failed with "merging PR #N failed", and nothing tried again (kh2-midgar PR #15, an 8-fix sweep, sat CONFLICTING; fi-v3-e2e PR #3 before it). Now, when the ledger is the only conflicted file, `merge-when-green` merges the base into the PR branch in a throwaway worktree. It keeps the base's ledger, adds the PR's own `(PR: …)` annotation back to each entry it annotated, pushes a normal merge commit (no force-push), and waits for the checks again. A conflict in any other file, or a PR that changed the ledger beyond its own annotation, still stops the watch, now with a message naming the reason. This also covers a merge that GitHub refuses for conflicts while it still reports the PR's mergeability as unknown.

## [3.6.0] - 2026-10-10

Measured overnight on 131 real auto-fix runs (2026-10-04 to 10-10, $49): about half the spend shipped nothing, and 71 runs ended stale before any fix. This release removes the causes found.

### Added
- **Every test suite runs.** Detection used to stop at the first suite it found, so kh2-midgar's auto-fixes ran `bats tests/` and never its 73 pytest files. Now every suite found runs, joined with `&&`: bats, Node, pytest, go, cargo, Gradle and Maven. `make test` (often a wrapper around the rest) is used only when nothing else is found.
- **Gradle and Maven.** `./gradlew test` (or `gradle test`) and `./mvnw test` (or `mvn test`). bruhsailer-helper (Gradle) had no test command and 36 of its items ended `stale: no test command`.
- **Node installs first.** A fresh fix worktree has no `node_modules`, so a bare `npm test` failed at base. Detection now installs with the lockfile's tool first (`pnpm install --frozen-lockfile`, `bun install --frozen-lockfile`, `yarn install --frozen-lockfile`, `npm ci`; with no lockfile, `npm install --no-package-lock`, so no lockfile ships with the fix). pytest runs through `uv run --frozen` in a uv project. A `pyproject.toml` with `tests/test_*.py` counts as a pytest suite.
- **`found-issues resolve <match> --deferred`** closes a `[deferred]` entry and keeps its defer trail.
- **Deferred review in `/found-issues:sync` (Phase 3).** A deferred entry with no `(until:)` never came back, and 194 sat across five ledgers, some for a machine that no longer exists. Sync now re-checks up to 20 of them per run once they are 30 days old. Gone ones close, ones whose blocker cleared go back to `[open]`, and the rest stay parked.

### Fixed
- **A repo with no test command queues nothing.** Before, such items were queued, claimed and retired stale. `log` now says why and points at `found-issues.autofix.testCommand`.
- **A red base is remembered.** kh2-midgar ran its whole suite at base for 21 items in a row on the same red base. A red base is re-run once (a flake is not red), then remembered by commit and test command, and the next item on that base retires without running the suite again.
- **No duplicate PRs.** Three agent-config auto-fix PRs were closed as duplicates of fixes an interactive session made for the same entries. A claim now skips an entry that another open PR (not auto-fix's own, and touching the ledger) annotates with the same entry. A ship re-checks with a fresh scan, and an entry fixed on the base meanwhile, or by another open PR, retires stale instead of opening a second PR. An entry deferred meanwhile still ships.
- **The fixer may run a compound test command.** Claude Code checks each part of an `&&` command on its own, so the allowlist now has a rule for each part. Only the last part (the test runner) may take extra arguments, so the fixer can never run `npm install <package>`.

## [3.5.1] - 2026-10-10

### Fixed
- On Git for Windows, an auto-fix could rewrite lines it never meant to change with CRLF line endings, and the verifier rejected the fix because its diff touched unrelated code. In one overnight kh2-midgar sweep this happened three times. A correct fix to `nw-wm-unlocked.yml:137` was thrown away on both attempts only because an untouched test block went from LF to CRLF. Now, before the tests and the verifier run, CR is stripped from every changed text file that had none at base. Files that had CRLF at base, new files and binary files keep their bytes. So does a checkout where git converts line endings itself (`core.autocrlf=true` or `eol=crlf`).

## [3.5.0] - 2026-10-10

### Added
- `found-issues tag <match> --retry` drops an entry's `(autofix-failed: ...)` tag and keeps its fix tag, so auto-fix tries the entry again. Before this, nothing could clear that tag, and the ledger is never edited by hand. A flaky test that failed a fixable entry (kh2-midgar, 2026-10-10) left it out of auto-fix for good. An entry with no such tag is refused and left unchanged, and `--retry` cannot be combined with another tag.

## [3.4.3] - 2026-10-10

### Fixed
- A flaky test failed a good auto-fix. When the suite went red once after a fix (on kh2-midgar, three `build.bats` tests that share a build lock), the attempt counted as failed. The next attempt was then told to fix tests that had nothing to do with its change, and after two attempts the entry was tagged `autofix-failed`. Now a red suite after a change is re-run once, and only a second red run counts. This applies to the fix loop, both ship runs, the retarget run and launcher B's verify. A watchdog timeout is never re-run, and the first run's log is kept as `<log>.first.log`. Base tests at claim are unchanged.

## [3.4.2] - 2026-10-10

### Fixed
- An auto-fix item queued from one checkout of a repo only started from a session whose folder was inside that exact checkout, so an item queued in a short-lived worktree (for example `.claude/worktrees/<name>`) waited forever; a live sweep sat queued for three days. The Stop-hook launcher now matches any session in the same repository (same git common dir): a sibling worktree or the main checkout drains it, and a separate repo nested under the item's folder no longer does.
- A base test run that the `runTimeoutMin` watchdog killed was reported as "tests fail at base", which hid the real cause when a suite is slower than the watchdog. It now retires as "base tests timed out after N min (raise found-issues.autofix.runTimeoutMin)".
- An auto-fix item whose landing branch was deleted on origin after its claim (the session's branch merged mid-run) could never ship: the PR was opened against the missing branch on every retry. Ship now finds the branch it merged into, replays only the item's own commits onto it, re-runs the tests there, and opens the PR against it; with no known merge target it stops with that reason. A landing branch is looked up by its full ref name (another branch that only ends in the same name no longer hides the deletion), a failed `gh` lookup and a fix that is already on the merge target are each named as such, a retarget whose tests fail puts the branch back where it was, and the rebased tree becomes the approved one so a sweep's ship retry still matches it.
- A test command that exits 124 by itself is no longer mistaken for the watchdog: the timeout message appears only when the watchdog actually fired, and names the limit it enforced.

## [3.4.1] - 2026-10-09

### Fixed
- Auto-fix's fresh fix worktrees lacked a repo's gitignored local files, so a suite that reads one (for example `tools/config.local.toml`) failed at base and every item retired "stale: tests fail at base". The new `found-issues.autofix.worktreeFiles` setting lists repo-relative paths (spaces and/or commas) that are copied into each fix and sweep worktree before the base test run, from the checkout auto-fix runs in or, for a linked worktree, from the main worktree. Only a path the repo gitignores is copied, so it can never reach a fix commit; a rejected, missing or tracked path is a run-log line and never fails the run. Off by default; set it with `found-issues config autofix.worktreeFiles "tools/config.local.toml"`.

## [3.4.0] - 2026-10-08

### Added
- First-touch hook: the first time a session reads or edits a file, the agent sees that file's open entries (up to 5, once per file per session). Codex: on the first `apply_patch` to the file.
- `found-issues list --path <path>` lists one file's open entries.
- `FOUND_ISSUES_SESSION_CONTEXT=lean` injects only a ~1 KB core of the rules (opt-in; it logged fewer planted bugs in the 3.4.0 eval).
- `FOUND_ISSUES_SESSION_CONTEXT=full` brings back the 3.3.x session-start text.

### Changed
- Session start injects about 4 KB instead of about 8 KB (measured on this repo's own ledger: 3965 B against 8255 B): the full rules stay, but the [open] list is replaced by the critical entries and up to 3 entries no file hook can surface.
- A resumed session no longer gets the session-start text a second time.
- Codex: re-run `found-issues install-codex-hooks`, then `/hooks`, to wire the new first-touch hook. Until then `found-issues doctor` reports the Codex hooks as incomplete, and a Claude session start says so once a day.

### Fixed
- The SessionStart hook injected no ledger entries at all when `found-issues` was found on PATH by its bare name (true in shells Claude Code spawns, where the plugin's bin is on PATH): the CLI path was never resolved, so the hook's lib was not found. It now resolves the name to an absolute path first.

## [3.3.1] - 2026-10-07

### Security
- The Claude auto-fix children are sandboxed. The fixer, verifier and classifier now run with `--restricted`: Edit/Write can only touch the run's worktree (a write elsewhere is refused), your user/project/local Claude settings are not loaded, and each role gets only the tools it needs. They also run with `--strict-mcp-config` and no MCP config, so none of your MCP servers is reachable. The fixer's test command runs inside the Claude OS sandbox (writes outside the worktree denied, network still open, no escape hatch, and the fixer does not start if a present sandbox runtime fails to come up). Codex children are unchanged. A test that writes outside the repo (a temp dir under `$HOME`, a cache outside the usual cache dirs) may now fail in an auto-fix run: look for "Operation not permitted" or "is outside" in the run log (`found-issues autofix status`) and fix the test or park the entry.
- On a host where Claude Code has no sandbox runtime (Linux without bubblewrap and socat, native Windows), the fixer still starts: `--restricted` and no MCP still apply, but its test command runs unsandboxed, and both the run log and `found-issues doctor` say so. The sandbox leaves the system temp dir and the usual per-user package caches writable (`~/.cache`, `~/Library/Caches`, `~/.npm`, the cargo registry, the Go module cache, gradle and maven caches), so `go test`, `cargo test`, `uv run pytest` and the like work as they do outside it; found-issues' own `~/.cache/found-issues` stays write-protected, and git commands run from the fixer's linked worktree can still write that worktree's index in the main repo's `.git`.

### Fixed
- Off-limits matching in auto-fix ignores case, so `src/Auth/login.py` and `.ENV` are kept out of unattended fixes like their lower-case twins, and `.envrc` now counts as a secrets file.
- Only `(fix: small|medium|large)` is a fix tag. Older free text such as `(fix: none known)` stays part of the symptom, and re-tagging an entry (`found-issues tag`, `log`, `decide`) no longer deletes it.
- An auto-fix claim that cannot reach `origin` (offline, VPN down) now waits and is rechecked on the next stop with `waiting: git fetch failed`, instead of taking a daily fix slot and failing with an `autofix-failed` tag. The wait counts toward `FOUND_ISSUES_AUTOFIX_WAIT_MAX` like any other.
- Auto-fix no longer leaves an uncommitted `(PR: ...)` annotation in your checkout's ledger when its PR lands on the branch you are on: the annotation rides the PR, so your next plain `git pull` is not aborted by "Your local changes ... would be overwritten". Entries origin never saw, a continuation batch, and a PR on a different branch are annotated in your checkout as before. Until that PR merges and you pull, your ledger shows the entry without the annotation; auto-fix remembers the entry as in flight for 14 days, so a later log or sweep does not queue a second paid fix for it.
- Two advisories now reach the model: the format-enforcer's `git`-mode warning and the branch-delete guard's "promote-guard skipped" note go out as PreToolUse `additionalContext` on Claude Code (stderr on a PreToolUse exit 0 was never delivered). Codex and hosts without `jq` keep stderr.
- `annotate-pr --pick` / `annotate-commit --pick` still refuse a pick that matches several co-located entries, and now print, for each candidate, a ready `--pick "<path:line> — <text>"` that selects only that entry (its full symptom or its date when a shorter run of words cannot tell it apart, for example "beta fails here" next to "beta fails there"). A fragment that matches no symptom can still select an entry by its date, and nothing else: suggested and annotation text never select. The hints for several ambiguous picks each start their own line.
- `found-issues defer --reason` turns `(`, `)`, `[` and `]` into `{` and `}` (`blocked on legal review (JIRA-1234)` is stored as `blocked on legal review {JIRA-1234}`), and a newline, carriage return or tab becomes a single space (a multi-line reason no longer splits the entry over several ledger lines), so the `(reason: ...)` annotation can no longer be cut short and a re-defer leaves no stray `)` or `]`. The `/found-issues:defer` example no longer uses parentheses.
- `found-issues promote` and the branch-delete guard now include `[deferred]` entries: a branch-only deferred entry blocks `git branch -d` until it is promoted, and `promote --apply` copies it verbatim (defer-cycle, reason and touches intact), skipping entries main already has.

## [3.3.0] - 2026-10-06

### Changed
- Codex auto-fix runs no longer inherit your interactive Codex model. The fixer and classifier run on `gpt-6.1-sol` (effort medium / low), the verifier on `gpt-6-astra` (effort high). Set `found-issues config autofix.codexModel inherit` (and/or `autofix.codexVerifierModel inherit`) to keep using `~/.codex/config.toml`.
- No dollar cap by default: `autofix.runBudget` and `autofix.sweepBudget` are now unset unless you set them (they were $3 / $10), and claude children get no `--max-budget-usd` without one. Daily caps and the per-child timeout still apply.
- A sweep no longer stops at 8 entries: it fixes every fixable entry and opens one PR per `autofix.sweepBatch` fixes (default 8). `autofix.sweepMax` is replaced by `autofix.sweepBatch` and still read when `sweepBatch` is unset.

### Added
- Opt-in Codex token caps: `autofix.codexRunTokens` and `autofix.codexSweepTokens` (unset = no cap). A run stops starting children at the cap and parks as `run budget spent (<N> tokens)`.
- Run log, `autofix status`, `doctor` and the PR body show the Codex model per role and tokens against the cap; `doctor` warns when the last Codex run failed on its model.

### Fixed
- A failed Codex turn (for example a model your account cannot use) is an outage that requeues, with the real error text, instead of a failed attempt; this now also holds for the verifier.
- A verifier that exits non-zero without leaving a verdict (a crash, a lost login, a timeout) is an outage too, on both launchers, instead of a reject. A spot item whose runs end in an outage `FOUND_ISSUES_AUTOFIX_OUTAGE_MAX` times in a row (default 3) now finishes failed with the last outage text, instead of re-running the paid fixer every day.
- The "last Codex run failed on its model" warning in `doctor` fires only when the error says the model was refused (not found, unsupported, unknown), not on a usage limit or an overload that merely names a model. A Codex error message that is not a JSON object is shown as is.
- A sweep's later batches no longer conflict with the batch PRs before them: a continuation skips every file an earlier batch of the chain changed (not only the ones its entries cite), drops a fix that touches one of them (the entry stays open for the next sweep), and leaves the PR branch's ledger alone (the source ledger is still annotated, so sync closes the entries as before).
- A full batch closes at the first file boundary whatever the last outcome was; a failed or skipped entry could carry it past the boundary and past `sweepBatch`.
- A continuation keeps the engine of its first batch even when a hook from the other harness launches it. The engine a sweep actually ran on is what its PR body and `autofix status` show, and a continuation shows the same landing-branch reason as its first batch.
- A sweep that follows another item in one `autofix run` drain no longer starts with that item's spend, so its token cap and recorded cost cover only itself.
- `found-issues config autofix.sweepMax --unset` works again (here and with `--global`); setting it is refused in favour of `autofix.sweepBatch`, and the listing shows `<n> (from legacy sweepMax)` on the `sweepBatch` row. `doctor` says when a dollar cap is set to a value the engine ignores, and `autofix status` shows a continuation's tokens as the whole chain against the sweep cap.
- A Codex model value that starts with `-` or is blank (a raw `git config` typo) is ignored with a warning in the run log and `doctor`, and the role's default is used; `inherit` is matched in any case.
- A classify pass whose engine turn failed tags nothing, even when the error text happens to look like an answer.

## [3.2.1] - 2026-10-06

### Fixed

- Auto-fix runs the repo's test command once in the fresh worktree before any fixer starts. A suite that already fails there ends the run as `stale: tests fail at base`, with the failing tests in the run log, instead of spending two engine attempts per entry on a red suite (a kh2-midgar sweep spent $4.88 on four entries this way). A sweep retires before its classifier runs; it spends the day's sweep slot, so a red base does not re-run the suite at every stop. The entry is not tagged and stays fixable.
- A sweep whose ship fails (a push that cannot reach GitHub, `gh pr create` failing, red tests or a changed tree at ship) keeps its branch and goes back to the queue. The next run, after 15 minutes, re-attaches a worktree to that branch and only ships: no fixer, no classifier, no cap. Before, `git branch -D` deleted every verified commit (one DNS failure lost a 2.5-hour, 8-fix sweep). The third failed ship (`FOUND_ISSUES_AUTOFIX_SHIP_TRIES`) ends the sweep failed and still keeps the branch, named in the result. A retry reuses a PR an earlier try opened. Crash reaping, `autofix off`, cancel and the never-launched sweep cleanup also keep such a branch.

### Changed

- The stop reminder blocks once per session only in a session that edited code: an Edit, Write, MultiEdit or NotebookEdit on a path that is not `.md`, `.mdx`, `.markdown`, `.txt`, `.rst` or `.adoc`. Other substantive turns without the marker, such as doc-only edits or a mutating Bash command, get one non-blocking reminder per session. A new `UserPromptSubmit` hook, `prompt-nudge.sh`, hands that reminder to the model with the next prompt. A scan of 101 transcripts found that most blocks bought a whole billed turn just to append the marker. `FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on` keeps the old block on every substantive turn. Codex is unchanged.
- `/found-issues:setup` asks when a sweep starts after you turn auto-fix on: 5 (the default), 10, 20, or any whole number. It writes `autofix.sweepThreshold` at the scope auto-fix was turned on in.

## [3.2.0] - 2026-10-05

### Changed

- Auto-fix starts from, and opens its PR into, the branch the session works on instead of the default branch: the tracked branch; for a merged branch, the base of its merged PR; for a never-pushed branch, its nearest pushed ancestor; the default branch when on it or detached. The item, run log and `autofix status` record the branch and why.
- `autofix status` lists waiting items and shows the landing branch of each run.
- Sync closes an entry whose `fi/autofix/*` or `fi/sweep/*` PR merged, whatever branch it merged into. Other stacked PRs still wait until their branch reaches the default branch.

### Added

- A spot item whose cited file is not on the landing branch yet, or has uncommitted or unpushed changes in the session's checkout, waits in the queue (`waiting=`) instead of spending a daily slot. It is rechecked at most every 15 minutes, on a stop inside its checkout, and retired stale after 3 days. Sweeps skip such entries.

### Fixed

- "Busy" means uncommitted or unpushed changes to the cited file, as intended. A checkout that was merely behind origin used to read as busy, so its items waited three days and its sweeps skipped nearly everything.
- A wait that ended in a claim no longer leaves `wait_since` and `wait_next` behind, so a requeued item's next wait starts a fresh clock instead of retiring stale at once.
- The sweep run log names why the landing branch was chosen, like a spot claim does.
- A sweep whose candidates are all skipped no longer spends the day's sweep slot.

## [3.1.4] - 2026-10-05

### Fixed

Two auto-fix fixes found by watching AltDoug/kh2-midgar on dougstation, each written by the auto-fixer:

- A sweep whose fresh worktree has no test command now retires as stale before it takes the day's sweep slot or runs the classifier. Before, a repo whose `origin/<base>` has no test command spent its daily sweep, and a classify run, on a sweep that could only end stale (PR #209).
- The sweep classifier writes `classify: skipped (no engine resolved)` or `classify: skipped (no engine on PATH)` to the run log when it cannot start, instead of returning silently, so a classifier that never ran no longer looks like one that classified nothing (PR #208).

## [3.1.3] - 2026-10-05

### Fixed

Seven hook fixes from the first live 3.1.x auto-fix sweep (PR #205), each approved by the sweep's verifier:

- All five `hooks/hooks.json` commands quote `${CLAUDE_PLUGIN_ROOT}`, so a plugin path containing a space no longer splits.
- The PostToolUse commit route skips a repeat run while HEAD has not moved since it last annotated, so a failed or no-op `git commit` no longer re-annotates the previous HEAD.
- The commit and merge routes ignore `git commit` / `gh pr merge` that appear only inside quoted text.
- A `cd` / `pushd` before `git commit` is resolved: the commit route runs against the repo the commit happened in and skips only when that is another repo or cannot be resolved.
- SessionStart no longer aborts when the home directory is unwritable; the first-run hint prints only once its marker was written.
- The SessionStart injection fills its 15-entry cap with unannotated entries first; entries already carrying `(PR: …)` / `(commit: …)` take leftover slots.
- The SessionStart sync gate fires only for `(until: pr:` and `(until: date:` triggers, not free-text ones.

## [3.1.2] - 2026-10-05

### Fixed

- A sweep left waiting in the queue from an earlier day no longer blocks every later sweep. Only one sweep may be queued or running at a time, and a queued sweep is launched only by a session that stops inside the checkout it was queued from, so a sweep queued from a checkout nobody returns to (here, a crash-requeued sweep rooted at a merged branch's worktree) stranded the repo's sweeps indefinitely. The next `log`/`sync` check now retires such a sweep as stale and queues a fresh one rooted at the current checkout. Fix written by the 3.1.1 auto-fixer (PR #203).

## [3.1.1] - 2026-10-05

### Fixed

- `annotate-pr` now sees every file a large PR touches. It read the file list from `gh pr view --json files`, which stops at 100 files, so on a 584-file phase-ship PR (`ByteTechSoftwares/sayciao#155`) whose first 100 files were all `.planning/` artifacts it reported "no [open] entries match" while entries citing touched source files were genuinely fixed. It now pages the REST files endpoint (`gh api --paginate repos/{owner}/{repo}/pulls/<N>/files`), up to GitHub's 3000-file ceiling, and warns when the list reaches that ceiling. If the paginated call fails it falls back to `gh pr view` and warns when that list is full at 100. The `gh pr create` hook's legacy prompt (`FOUND_ISSUES_AUTO_ANNOTATE=off`) uses the same list, and both of that hook's paths now pass an incomplete-list warning on to the agent with the `--pick` command (the hook used to discard stderr).

## [3.1.0] - 2026-10-05

### Added

- `found-issues autofix search <id> <regex> [<path>...]` and `autofix search <id> --files [<path>...]`: read-only `git grep` / `git ls-files` in a claimed item's worktree, capped at 200 lines. The regex follows `-e` and paths follow `--`, so no argument becomes a git flag. The fixer and sweeper briefs, the headless fixer prompt and allowlist, and the headless verifier's prompt and allowlist all offer it. It covers new untracked files (honouring `.gitignore`), so a fixer can find the test file it just wrote. Some Claude Code builds give these unattended runs no Grep/Glob tools (a headless `claude -p` here exposes only Bash, Edit, Read and Write), and `rg`/`fd`/`git grep` can each launch a program through their own flags, so this fixed form is the only search they are allowed. Headless children now find this CLI's own `found-issues` first on PATH.

### Fixed

- A repo whose open entries are untagged now gets auto-swept. Untagged entries count toward `sweepThreshold`, and every `log` and `sync` re-checks the threshold (before, only a tagged `log`, `tag`, `decide` or a sync that woke an entry did). Only a sweep's classify pass tags entries, so a backlog logged before fix tags existed could never trigger one: on dougstation, `kh2-midgar` sat at 34 untagged entries and `0/1 sweeps` with auto-fix on. An untagged entry counts only until a sweep's classifier has been shown it once: one it leaves out as unsure (or whose tag is refused) then waits for a human `tag`, so a repo of vague entries cannot queue a paid sweep every day.

## [3.0.5] - 2026-10-04

### Fixed

- Entries whose location carries a comma-separated line list (`file.bats:157,341` or `a.bats:10-12,30`) now parse: the path is kept and the first number becomes the line. They used to fall through to an unparsed location, so line-based matching and staleness skipped them.
- `fi_repo_id` no longer prints the raw origin URL when a github.com remote does not end in `org/repo` (for example `https://github.com/onlyorg`). It now fails, which every caller already treats as "not a GitHub repo", so annotate-pr can no longer write a malformed `(PR: <url>#N)` reference.
- `/found-issues:fix` (and the Codex `fi-fix` skill) closes an already-fixed entry with `annotate-commit <sha> --force --pick` only after `git show <sha> -- <path>` shows the symptom removed. The previous instruction omitted `--force`, which the v2.4.0 guard requires for a SHA already on the default branch, so the step always exited 2.

These three fixes were produced by the 2026-10-04 auto-fix sweep and approved by its verifier; the sweep's session exited before it pushed them, so they were recovered and shipped by hand.

## [3.0.4] - 2026-10-04

### Fixed

- Commit and PR hook auto-annotation no longer tags an entry that already carries a closing `(PR: ...)` or `(commit: ...)` annotation. An unrelated, already-fixed entry citing the same line a commit touched used to receive `commit-auto: <sha>`, because nothing skipped entries that were already annotated. Hook mode now leaves them out of its candidates (they also stop counting as a file contest); an explicit `--pick` or `--all` is unchanged.

## [3.0.3] - 2026-10-04

### Fixed

- Children of an auto-fix run (the fixer, the verifier, the test command) no longer inherit `FI_AF_PID`, the launcher A run's own pid. A test suite that claims and cancels an item in its own fixture state recorded that real pid and sent the run a TERM: in this repo every launcher A sweep died a minute or two in, as soon as its fixer ran `tests/autofix-cancel.bats`. `tests/helpers.bash` clears it too.

## [3.0.2] - 2026-10-04

### Fixed

- Auto-fix runs the repo's test command without `FOUND_ISSUES_AUTOFIX_CHILD`. The command inherited the marker the engine sets on its own children, so in this repo every session-start test of the interactive path went red and the first live auto-fix failed with tests that pass anywhere else. `tests/helpers.bash` also clears an inherited marker, for a fixer that runs `bats` directly.
- `found-issues autofix test`, `autofix verify`, `fix test` and launcher A's retry feedback now list the failing tests (TAP `not ok` lines with their `#` diagnostics; pytest `FAILED`, go `--- FAIL:`, jest `FAIL` lines) before the last lines of the log. They printed only the tail before, which on a full bats run left the failures out.

## [3.0.1] - 2026-10-04

### Fixed

- `sync` now closes an entry whose PR merged into a branch other than the default one (a release branch, a stacked PR) once a later merged PR brings that branch into the default branch. Before, such entries stayed `[open]` forever: v3's own phase PRs merged into `release/v3`, so their entries never flipped after 3.0.0 reached `main`. One `gh pr list` call per base branch per sync.

## [3.0.0] - 2026-10-04

Opt-in auto-fix and auto-sweep (spec: `docs/superpowers/specs/2026-10-03-autofix-v3-design.md`).

### Breaking

- See `docs/versioning.md` § "3.0.0 — breaking changes": new ledger tags,
  the reshaped `/found-issues:fix`, two new statusline buckets, quiet
  headless sessions, and (only when switched on) self-merging fix PRs.

### Added

- Fix tags on entries — `(fix: small|medium|large)`, `(decide: <question>)`,
  `(manual: <why>)` — set with `found-issues log --fix|--decide|--manual` or
  `found-issues tag`. Off-limits paths (CI, secrets/auth, dependency
  manifests and lockfiles, migrations, untracked or outside the repo) are
  always tagged `(manual: off-limits: <category>)`.
- Decision queue: `found-issues decide` lists open questions;
  `found-issues decide <match> --answer "<text>"` records `(decided: <text>)`.
  New `/found-issues:decide` command; SessionStart says how many are waiting.
- `found-issues defer --until pr:<owner/repo#N>|date:<YYYY-MM-DD>|"<text>"`;
  `sync` returns a deferred entry to `[open]` when its PR merged or its date
  passed.
- Auto-fix queue: with `git config found-issues.autofix true` in a GitHub
  repo, `found-issues log --fix small …` queues the entry and prints
  `AUTOFIX-QUEUED <id>`. Logged inside a fixer, it queues without the marker.
- `found-issues autofix run <id> [--engine claude|codex]` (launcher A). It:
  - claims under a per-repo lock (stale after 60 min) and the daily cap
    (`found-issues.autofix.dailyFixes`, default 5);
  - cuts a `fi/autofix/*` worktree from `origin/<default>`;
  - runs a headless fixer (`claude -p … --permission-mode dontAsk
    --permission-prompts none`, sonnet, or `codex exec --sandbox
    workspace-write`);
  - re-runs the tests itself;
  - gets an opus/high read-only verdict;
  - opens a PR, annotates the ledger on the PR branch and in the checkout,
    and arms auto-merge (falling back to `autofix merge-when-green`).

  At most 2 attempts. A failure tags `(autofix-failed: <reason>)`. Spend is
  capped by `found-issues.autofix.runBudget` (USD, default 3) and
  `.runTimeoutMin` (default 20).
- `found-issues autofix status | on | off | claim | diff | ship | release |
  merge-when-green`.
- Launchers. On `AUTOFIX-QUEUED`, the PostToolUse hook picks one:
  - In a Claude Code session in auto or bypassPermissions mode (launcher B),
    it asks the main agent to start the plugin agent
    `found-issues:found-issues-fixer` in the background. The agent works only
    through `found-issues autofix claim|brief|test|verify|ship|release`.
  - In other modes and on Codex, it starts a detached
    `found-issues autofix run` (launcher A).
  - Items still queued when the session stops get launcher A
    (`FOUND_ISSUES_AUTOFIX_STOP_GRACE`, default 60 s).
  - Inside a subagent or a fixer, nothing launches.
  - `FOUND_ISSUES_AUTOFIX_LAUNCHER=headless` forces launcher A.
- `found-issues autofix brief | test | verify <id>`. `autofix ship` ships only
  the exact tree the verifier approved, on both launchers. `autofix run`
  refuses an unknown id and exits 3 capped, 4 locked, 7 engine outage.
- Auto-sweep. When `log`, `tag`, `decide` or `sync` brings the fixable-now
  count to `found-issues.autofix.sweepThreshold` (default 5), or records a
  fixable critical `(fix: medium)`, one sweep is queued and
  `AUTOFIX-SWEEP-DUE <id>` is printed (at most `dailySweeps`, default 1, a
  day). The sweep:
  - classifies up to 20 untagged entries and wakes `(until: <text>)`
    entries whose trigger has happened (one read-only model call; tags go
    through the same off-limits rules);
  - fixes up to `sweepMax` (default 8) entries, critical first, then by
    file, then oldest, each through the same fix → tests → verifier loop,
    one commit per approved entry; any other outcome is recorded on that
    entry alone;
  - opens ONE self-merging PR on `fi/sweep/<date>-<n>`, annotating every
    fixed entry. Budget: `found-issues.autofix.sweepBudget` (USD estimate,
    default 10).
  - `autofix off` mid-sweep requeues it (nothing ships after the switch);
    a sweep requeued the same day keeps the cap it took, and a sweep over
    the cap retires stale instead of stopping the day's spot fixes. Ship
    drops a half-done entry, so only committed, approved entries ship.
- The hook launches sweeps like single items: the plugin agent
  `found-issues:found-issues-sweeper` (launcher B, driving
  `found-issues autofix next|test|verify|release|ship`) or a detached
  `autofix run` (launcher A).
- `found-issues fix workspace | test | ship`: `/found-issues:fix` now works
  in a fresh worktree on its own branch, runs the repo's own test command,
  and ships through one command that commits the `(PR:)` annotation onto
  the PR branch. Already-fixed entries close with `resolve --verified ai`
  instead of an archiving sync. `fix ship --source <root>` names the
  ledger to annotate (`fix workspace`'s `source=`), so a session in a
  linked worktree annotates its own ledger, not the main checkout's.

- `found-issues config [<key> [<value>|--unset]] [--global]`: list, get,
  set and unset the `found-issues.autofix.*` settings with validation.
  Turning auto-fix on prints that fix PRs merge themselves.
- `found-issues autofix cancel <id>`: retires a queued or running item as
  `cancelled` and stops its background run and engine process group; the
  ledger is untouched.
- `found-issues autofix status` shows each running item's launcher,
  decisions waiting, recent results newest first with PR links and cost,
  and today's spend.
- Statusline: `🔧N` (auto-fix runs in progress) and `❓N` (decisions
  waiting); `status --format=json` adds `decisions` and `running`.
- SessionStart, interactive sessions only: "Since last session: fixed N
  (PR …), M failed (reason), K decisions waiting" (`found-issues autofix
  summary [--peek]`).
- `found-issues doctor` has an Auto-fix section: on/off and why, test
  command and its source, gh auth, `claude`/`codex` versions, engine, caps.
- `/found-issues:setup` has an auto-fix step that states, before enabling,
  that fix PRs merge themselves and runs bill your account, with the caps
  and the off switches.

### Changed

- `/found-issues:fix` no longer needs a `bats`-only tool permission and reads
  the ledger with `list --json --cwd <repo root>`.

### Fixed

- PostToolUse context (annotation suggestions, `--pick` prompts) now reaches
  Claude. Claude Code shows `hookSpecificOutput.additionalContext` to the
  model but writes plain PostToolUse stdout to its debug log only.
- Headless sessions (auto-fix children, `claude -p`) no longer receive the
  first-run hint or the daily statusline, jq and Codex notices, and no
  longer use them up before a person sees them.
- A launcher A child that inherited `CLAUDE_CODE_ENTRYPOINT=cli` is now
  treated as headless too (`FOUND_ISSUES_AUTOFIX_CHILD=1`).

## [2.10.4] - 2026-10-03

Fix batch 5 of the 2026-10-03 audit: CLI hygiene.

### Fixed

- **Unknown flags are refused, not ignored.** `uninstall`, `archive`,
  `promote`, `defer`, `resolve`, `promote-deferred`, `install-statusline`
  and `uninstall-statusline` swallowed anything they did not recognise, so
  `uninstall --help` ran a real uninstall and `archive --dry-runn` archived
  for real. Each now exits 2 on an unknown flag or a flag missing its value,
  and answers `-h`/`--help`. `defer` accepts `--reason=x` and
  `--mute-until=YYYY-MM-DD`; `resolve` accepts `--match=` and `--verified=`
  and refuses a misspelled `--verified` instead of defaulting to `ai`.
  `install-statusline --dry-run`/`--apply`/`--language` require `--target`,
  and a bare `--target` prints usage instead of an unbound-variable crash.
- **`log` input.** A newline or carriage return in the input is refused (it
  could forge a second ledger entry). `log --critical` on an
  already-open entry escalates it to `[!]` instead of reporting a duplicate.
- **Dedup keys.** Two symptoms that differ only after a `(` (for example
  `parse() returns None` and `parse() raises on unicode`) were the same key,
  so the second was dropped as a duplicate; keys now strip only the
  annotation tail. Re-logging a repo-prefixed location (`Repo:src/a.go:12`)
  or a path containing a space is deduped: the new entry is keyed by the
  same parser that keys existing ones.
- **Ledger lookup.** `log` from a subdirectory of a repo whose ledger is the
  root `.found-issues.md` created a new nested `docs/found-issues.md`; it now
  uses the repo's ledger.
- **Default branch.** With `origin/HEAD` unset and no answer from `gh`, the
  default branch was the literal `main`, so in a `master` or `trunk` repo a
  commit annotation never closed. The fallback now takes the first of
  `main`/`master`/`trunk` that exists (remote-tracking, then local), then
  `init.defaultBranch`. The branch-delete guard uses the same order.
- **`promote` dedup.** `promote` and `promote --apply` compared lines
  verbatim, so an entry the default branch had already fixed or archived was
  listed and re-copied as `[open]`. They now match by entry against the
  default branch's ledger (any status) and its archive.
- **Deferred touches.** A non-critical deferred entry whose symptom contains
  `[!]` was treated as critical and auto-promoted. And the touched entry was
  re-found by prefix, so with `— foo` and `— foo bar` side by side the count,
  threshold and auto-promote could be read from the wrong one.
- **Statusline install/uninstall.**
  - `uninstall-statusline --target` left the `__fiSeg(...)` / `_fi_seg(...)`
    call behind for plain `console.log("x")` / `print("x")` hosts while
    removing the block that defined it; it now uses the same literal strip
    as the migration path.
  - A start marker with no matching end marker made install and uninstall
    delete every line after it. Both now refuse, and uninstall takes a
    `.fi-bak-<timestamp>` backup first.
  - A symlinked statusline (dotfiles repo) was replaced by a regular file on
    every rewrite. Install and uninstall now write through to the link's
    target and keep the link.
  - `install-statusline --target` spliced every `LINE1=` assignment (the
    segment rendered twice) and spliced echoes that pipe or redirect (into
    jq's filter or a `>&2` word). It now splices only the last `LINE1=`, and
    skips echo/printf lines with a pipe or redirect outside quotes.

## [2.10.3] - 2026-10-03

### Fixed

- **Codex hooks survive plugin updates.** `install-codex-hooks` wrote
  `hooks.json` entries pointing into Codex's plugin cache, whose path embeds
  the version (`…/found-issues/2.10.0/hooks/…`); Codex deletes the old
  version's directory on update, so every update left the hooks pointing at
  nothing until re-installed — and re-installing changed the entry text,
  which voids the trust Codex pins to it, so every release also needed a new
  `/hooks` review. Entries now run stable shims under
  `$CODEX_HOME/found-issues/hooks/` that resolve the newest cached
  found-issues at run time (numeric version order, not lexical). The entries
  are byte-identical across updates: install and trust once. Installed from a
  checkout outside the cache, a shim runs that checkout. `doctor` reports a
  shim that no longer resolves as stale; `uninstall-codex-hooks` removes the
  shims. One-time migration: re-run `found-issues install-codex-hooks`, then
  `/hooks` in Codex.

## [2.10.2] - 2026-10-03

Fix batch 4 of the 2026-10-03 audit: process creations. On Git Bash every
fork and exec is a Windows process creation (and leaks a kernel token while
the foreground lock is armed), so these are user-visible there. Measured in a
Linux container with strace, same ledger, before -> after:

| Event | before | after |
|---|---|---|
| SessionStart (8 open entries) | 652 | 129 |
| Stop | 22 | 11 |
| PreToolUse Edit, non-ledger file | 7 | 0 |
| statusline segment, cold | 621 | 92 |
| sync, 8 / 80 open entries | 581 / 5,894 | 58 / 700 |
| list --json | 444 | 173 |

### Fixed

- **Builtin entry parser.** `fi_parse_entry_vars` sets `FE_*` variables with
  bash regexes only; `fi_parse_entry` prints from it. A differential over
  2,325 real ledger lines gave identical output on bash 5 and 3.2. Sync, log,
  annotate, the branch-delete guard and the post-commit hook read the
  variables instead of re-splitting the output with grep pipelines.
  (ledger-5, cli-10, annot-2)
- **Builtin dedup keys and membership tests** (`fi_dedup_key_v`,
  `fi_nl_has`, `fi_icontains`); the repo root is resolved once per process.
  (cli-10, annot-1, cli-12)
- **Sync asks gh once per distinct PR, without jq**: gh's built-in `--jq`
  returns the fields, so a machine with gh but no jq now closes merged PRs.
  (ledger-7, ledger-8b)
- **Mode detection reads its cache before `gh auth status`** (a network call);
  `log`/`defer`/`resolve` no longer run mode detection at all. A failed
  default-branch lookup is cached for 10 minutes instead of retried on every
  sync. (ledger-8a/c, cli-11)
- Sync skips the whole-history rename scan for never-tracked locations and
  computes the spaced-path recovery only for missing files. (ledger-6)
- Hooks: the format enforcer exits before jq unless the payload names a
  ledger; the Stop hook reads its fields with builtin regexes; SessionStart
  skips sync and status when nothing is [open]; the branch-delete guard
  builds main's key set once per repo, not per branch. (hook-6, hook-7,
  hook-11, hook-12)
- SessionStart caps criticals by `FOUND_ISSUES_SESSION_INJECT_MAX` too and
  cuts injected lines at 240 bytes. (hook-20)
- Statusline autosync: one stamp per ledger (it was global, so only one of
  several open repos synced), no spawn when the stamp cannot be written, and
  the spawned sync runs in the rendered repo. (status-1, status-2, status-3)
- `annotate-commit --hook-auto` skips the default-branch guard (it writes
  only non-closing suggestions). (annot-13)

## [2.10.1] - 2026-10-03

Fix batch 3 of the 2026-10-03 audit: the rules reach Claude, and what the
prompts tell the agent matches what the CLI does.

### Fixed

- **The agent rules now reach Claude Code sessions.** They were assumed to
  load through `skills/rules/SKILL.md`, but that skill's
  `disable-model-invocation: true` keeps it OUT of the model's context unless
  the user types its slash command — confirmed live (no `found-issues:rules`
  in the session's skill list, no rules text in context). Claude sessions
  logged issues only when the user's own CLAUDE.md told them to.
  SessionStart now injects the rules body on Claude Code as it already did
  on Codex. (audit prompt-17)
- **Codex skill descriptions are valid YAML.** Several contained `: `
  (`reality: flip`, `(PR: org/repo#N)`), which a strict YAML loader rejects
  as a plain scalar; they are now double-quoted, with a strict-parse test.
  (cli-19)
- Rules and command docs describe the hook's non-closing `-auto` suggestion
  and the `--pick` confirm step, close entries with `found-issues resolve`,
  and list the `-auto`/`(verified:)` tokens. (prompt-1, prompt-16)
- The terse Stop message carries the literal marker to copy, and the rules
  say it is asked on the first tool-using turn, not every turn. (prompt-12)
- `log` rejects a `--critical` that is not the first argument instead of
  logging it into the location; `log.md` single-quotes the entry.
  (prompt-14)
- `sync.md` passes `--dry-run` through and documents every output section,
  including the awaiting-confirmation block. (prompt-15)
- `status.md` tells `0 open` (clean ledger) from empty output (no ledger
  found from this directory). (prompt-19)
- Codex skills: harness-neutral tool wording, and the Claude `/fi` alias
  literal the setup check compares against is no longer rewritten.
  (prompt-13)

## [2.10.0] - 2026-10-03

found-issues was installed in Codex on the author's own machine for months
with no hook ever firing: `~/.codex/hooks.json` held none of its entries,
nothing said so, and Codex sessions never logged an issue. This release
makes Codex a first-class harness and makes the gap impossible to miss.

### Added

- **Stop nudge on Codex.** `install-codex-hooks` now registers
  `stop-reminder.sh` for Codex's Stop event. Codex's Stop payload carries
  the final reply as `last_assistant_message` (the `stop.command.input`
  schema in Codex 0.159), so the marker check needs no transcript parsing —
  the reason it was left out before. Same discipline as Claude: at most one
  block per session, only on a turn that made a tool call, answered with
  `{"decision":"block","reason":...}`.
- **`doctor` has a Codex section**: found-issues installed in Codex but its
  hooks never wired, wired at stale paths after a plugin update, or wired
  but not yet trusted through Codex's `/hooks` review (Codex silently skips
  untrusted entries).
- **Claude sessions say once a day when the Codex install has no hooks**,
  since doctor is usually run from Claude.

### Fixed

- **The format enforcer reads Codex edits.** Codex edits files through
  `apply_patch` (patch envelope in `tool_input.command`, no `file_path`), so
  a `Write|Edit|MultiEdit` matcher never saw a Codex ledger edit. The Codex
  matcher now includes `apply_patch`, and the enforcer validates the added
  lines of every hunk that targets the ledger.
- `install-codex-hooks` ends with the `/hooks` trust step instead of the
  outdated "no Stop hook" note; setup, README and AGENTS.md say the same.

## [2.9.3] - 2026-10-03

Fix batch 2 of the 2026-10-03 audit: guard bypasses.

### Fixed

- **The branch-delete guard reads the command as shell words.** It used to
  delete every quoted span and regex-match the rest, so a quoted operand
  (`git branch -D "$b"`, `git branch -D "feat/x"`), a quoted flag
  (`git push origin "--delete" x`, `-'d'`), git global options
  (`git -C dir branch -D x`, `git -c k=v ...`) and bundled short flags
  (`-df`, `push -fd`) all deleted a branch unchecked. Words now keep quoted
  content and drop the quote characters, `git -C` runs every check in that
  directory, and a `$variable` branch name (a delete loop) is blocked with a
  request to delete by literal name. Text that only appears inside a string
  (`printf 'git branch -D x'`) is still inert. (audit hook-2, hook-3, hook-4,
  ledger entry `hooks/pre-branch-delete.sh:92`)
- **The format enforcer checks the full lines an Edit leaves behind.** It
  validated only `new_string`, so a sub-line edit of `[open] … x.sh:4` to
  `[fixed] … x.sh:4` closed an entry with no verification token. Edits (and
  MultiEdit, in order) are applied to an in-memory copy and every touched
  line is validated; untouched lines are not. (hook-5)
- **Both blocking hooks find their lib on Codex.** Without
  `CLAUDE_PLUGIN_ROOT` (every Codex hook) they looked for the CLI on `PATH`,
  which GNU `readlink -f` resolved against the CWD, so both guards allowed
  everything. They now look next to themselves first, and say so on stderr
  when the lib is still missing. (hook-14)
- **The block message no longer advertises the guard's off switch** to the
  agent reading it, and gives the concrete promote sequence instead.
  (prompt-6)
- **Large Bash commands no longer stall the Bash hooks.** The zero-fork
  gate's escape pass is quadratic in bash: a 70 KB heredoc cost ~4 s per
  hook in a UTF-8 locale. Payloads over 16 KB now skip the gate and take the
  full path (~0.5 s at 70 KB); the gate itself runs in byte mode.
- **A missing `jq` is reported.** The blocking hooks fail open without jq;
  `doctor` now warns, and SessionStart says so once a day. (hook-18)

## [2.9.2] - 2026-10-03

Fix batch 1 of the 2026-10-03 audit (`docs/audits/2026-10-03-audit/`): data
loss and false closes.

### Fixed

- **Sync no longer reverts writes that land while it runs.** Sync reads the
  ledger, spends seconds per annotated PR asking `gh`, then moved its copy
  over the file, so a `defer`, `resolve` or hook annotation made in that
  window printed success and vanished. Sync now snapshots the ledger first,
  refuses to write if it changed (retrying its pass once), and skips the
  write entirely when nothing changed. (audit ledger-1)
- **Ledger rewrites stay on the ledger's filesystem and keep its mode.**
  Temp files were made in `$TMPDIR`, so the final `mv` could degrade to a
  non-atomic copy and always left the ledger `0600`. (ledger-2)
- **`archive` deletes by line number.** It removed archived entries with
  `grep -F -x -v`; one invalid UTF-8 byte made grep treat the ledger as
  binary and the rewrite dropped every `[open]` entry. It also removed every
  identical copy when the count rule picked one, and re-archived a line
  ending in a tab on every run. The active file is now rebuilt and
  line-count-checked before the archive is appended. Old-mawk-safe date
  regexes. (ledger-3, ledger-15, ledger-4)
- **A bare `annotate-pr N` / `annotate-commit` only suggests.** Without
  `--pick`/`--all` the CLI matched entries by touched FILE alone and wrote the
  closing `(PR:)`/`(commit:)` token, so an unrelated entry citing a touched
  file was closed for good on merge. A bare run now writes the non-closing
  `(PR-auto:)`/`(commit-auto:)` suggestion and prints the `--pick` command to
  confirm; SessionStart, the rules and the command docs now say `--pick`.
  (prompt-2)
- **The printed confirm command names the resolved commit, not `HEAD`.**
  Running it after another commit annotated the wrong SHA. (annot-10)
- **`log` refuses a symptom ending in an annotation.** "broke in
  (commit: abc1234)" was parsed as a fix reference and closed by the next
  unattended sync. Only `(suggested: ...)` is accepted. (cli-4)
- **Renames of non-ASCII files are followed**, not tombstoned (`git log` now
  runs with `core.quotepath=off`). (ledger-12)
- **No `(commit-stale:)` demotion in shallow clones** or for ambiguous short
  SHAs, where git simply cannot see the commit. (ledger-11)
- **Sync and archive skip a ledger with merge-conflict markers.** (ledger-17)
- **Stop hook fails open when `transcript_path` is missing** instead of
  exiting 1. (hook-8)

## [2.9.1] - 2026-10-03

### Fixed

- **Unattended syncs no longer auto-archive.** Sync fires with no user action
  from three places: SessionStart, the statusline segment autosync (every
  600 s) and the post-merge hook route (`gh pr merge|close|reopen`). Each one
  ended in the auto-archive pass, so once a `[fixed]` entry passed 30 days
  (or more than 50 were fixed) the first session to render moved entries into
  `docs/found-issues-archive.md` and left an uncommitted rewrite of two
  tracked files in whatever checkout it sat in, shared and merged worktrees
  included. Those three callers now run sync with
  `FOUND_ISSUES_AUTO_ARCHIVE=off`; an explicit `/found-issues:sync` (or
  `found-issues sync`) still archives. Closures (`[open]` → `[fixed]`) are
  unchanged. An env var rather than a new sync flag because SessionStart
  resolves the CLI via `PATH`, which can be an older CLI that would reject
  an unknown flag and skip the sync entirely; every CLI since v0.1.9 honors
  the variable. Codex hooks run the same scripts and get the fix too.

## [2.9.0] - 2026-10-03

### Changed

- **Bash hooks and the statusline segment start almost no processes.** On
  Windows 11 every process creation can leak a kernel token while the
  foreground lock is armed, and under Git Bash every fork and exec is a
  Windows process. Measured on dougstation (2026-10-03), the plugin's two
  Bash hooks were the biggest named hook source after agent-config #560.
  Process creations (Linux strace, fork + exec) per call, old vs new:

  | Path | Before | After |
  |---|---|---|
  | 300 real Bash commands from local transcripts, both hooks, mean | 46.9 | 5.7 (8.2x) |
  | same, median | 35 | 2 |
  | `pre-branch-delete.sh` on a non-delete command | 21 | 1 |
  | `post-bash-dispatch.sh` on a command no route handles | 14 | 1 |
  | `git commit` that touches no cited file (post hook) | 369 | 57 |
  | `status --format=segment`, warm, autosync not due | 57 | 1 |

  - **`lib/hook-gate.sh`** (new): both Bash hooks read stdin with `read` and
    decide relevance with `[[ ]]` matches on the raw JSON before any
    `jq`/`sed`/`$(...)`. Each gate tests a necessary condition of its hook's
    own matchers, so a skipped call is one the hook would have let through
    silently anyway. `pre-branch-delete` matches the command with quoted
    spans deleted, so its gate tolerates a quoted span spliced between
    letters (`git bra''nch -D x`). A `\uXXXX` escape in the payload, or
    `FOUND_ISSUES_HOOK_GATES=off`, runs the full hook.
  - **`fi_annotate_auto`** (annotate-commit / annotate-pr) skips an `[open]`
    entry before parsing it when no touched file's basename occurs in the
    line. Every one of the three match forms needs that basename inside the
    entry's path, so the result is unchanged. The cost of parsing was ~30
    processes per open entry on every commit.
  - **`lib/segment-cache.sh`** (new): `status --format=segment` is answered
    by a fast path at the top of the CLI, using builtins only. The cached
    segment is served only when the key matches (CLI version,
    `FOUND_ISSUES_STALE_DAYS`, today's date, locale, ledger path) and the
    ledger's bytes equal the bytes stored with it. A due autosync, bash older
    than 4.2, or anything else unusual runs the full count. The autosync
    stamp now also holds its epoch (the mtime is unchanged), so the fast path
    can check the throttle without `stat`. `FOUND_ISSUES_SEGMENT_CACHE=off`
    disables the cache.

  Evidence that nothing else changed: `tests/hook-gates.bats` runs a corpus
  of commands through each hook with gates on and off and compares exit
  code, stdout, stderr and the dispatched CLI calls. 18 new bats cases.

## [2.8.0] - 2026-09-14

### Added

- **`hooks/stop-reminder.sh` blocks at most ONCE per session.** A 30-day
  harness audit (2026-09-13) counted 444 of 669 Stop blocks as this marker
  check, and every block forces one more full-context request whose only
  content is the `<!-- found-issues-checked: ... -->` marker. The habit the
  block teaches is per session, not per turn: the first marker-less
  substantive Stop in a session still blocks and asks for the marker; every
  later Stop of that session passes, while the SessionStart injection of
  open entries keeps the ledger in view. State is one empty file per
  session under `~/.claude/found-issues/reminded/`, written at block time
  and reaped after 7 days. `FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on`
  restores the per-turn block. A payload without `session_id` (bare local
  invocations) keeps no state and blocks every time; a `session_id` that is
  not a plain file name is ignored rather than used as a path. Five new
  bats cases.

## [2.7.1] - 2026-09-03

### Fixed

- **`hooks/pre-branch-delete.sh` no longer false-positive-blocks three
  ways**, all observed 2026-08-28 while pruning 26 fully-merged branches:
  - The guard now also reads the default branch's `found-issues-archive.md`
    (sibling of the tracked issues file) when building the "promoted"
    dedup-key set. `cmd_archive` (lib/archive.sh) moves closed `[fixed]`
    entries out of the working ledger to keep it lean; a branch's `[open]`
    entry that was merged, flipped to `[fixed]`, and later archived
    disappeared from the guard's view entirely and read as "not yet
    promoted."
  - Quoted string content is now stripped from the command before
    pattern-matching (same technique as `stop-reminder.sh`'s
    `bash_turn_mutates()`), so a deletion command that only exists as a
    string literal — e.g. `printf 'git branch -D old' | pbcopy` for an
    operator handoff — reads as inert text instead of a command being
    executed. This also stopped that same false match from collaterally
    blocking unrelated steps chained in the same Bash tool call. A real,
    unquoted delete is still caught.
  - The greps that read parsed entry content (`fi_dedup_key_for_line`'s
    field extraction, the dedup-key set-membership check) now run under
    `LC_ALL=C`. Ledger entries routinely contain em-dashes
    (CONTRIBUTING.md's own house style for the separator), and under a
    UTF-8 locale that multi-byte content made grep die with `illegal byte
    sequence` on every run.

## [2.7.0] - 2026-08-28

### Changed

- **Smart-fire counts `Bash` as substantive only when the command mutates
  something** — a redirect (`>`/`>>`, not `2>&1` or `>/dev/null`), `sed -i`
  / `perl -i`, a file verb (`mv cp rm rmdir mkdir touch ln tee chmod chown
  install rsync patch`), a `git` write verb (`commit push merge rebase
  cherry-pick revert apply am add rm mv checkout switch restore reset stash
  tag worktree`), a `gh` write verb (`pr create|merge|edit|…`, issue /
  release / repo writes, `api -X POST|PATCH|PUT|DELETE`), a package-manager
  install/remove, or an interpreter fed a heredoc (`python3 - <<`). Quoted
  strings are dropped before matching, so a `>` inside a commit message is
  text. `Edit`/`Write`/`MultiEdit`/`NotebookEdit` are substantive as before.
  Before: under bypass-permissions mode every turn carries a Bash call, so a
  bare `open <folder>` reply was blocked for a marker — 54 of the 86 stop
  blocks in a 60-session Work audit (2026-08-28) landed on turns with zero
  Write/Edit, costing ~109k output tokens and 17.6 min of recovery turns.
  Without `jq` the hook keeps the old any-Bash behaviour (fail-closed).

## [2.6.0] - 2026-08-17

### Added

- Hook-inferred annotations are now recorded as **suggestions** —
  `(PR-auto: org/repo#N)` and `(commit-auto: <sha>)` — instead of the closing
  `(PR:)`/`(commit:)` forms. `sync` never flips an entry to `[fixed]` on a
  suggestion; it reports landed ones as awaiting confirmation and names both
  routes (confirm with `--pick`, or delete the token). An explicit
  `--pick`/`--all` rewrites the suggestion in place to the closing form —
  that rewrite *is* the confirmation.
- `annotate-*` in `--hook-auto` mode now refuses to annotate an entry whose
  own body says it is deliberately being left open ("left `[open]`",
  "stays open", "the fix belongs in …", "out of scope", "this repo only", …).

### Changed

- The skipped-candidate report names a per-entry *reason* (`cited line not
  touched`, `entry says it is deliberately left open`, `shares a touched file`,
  `mass-touch guard`) instead of reporting every skip as a file contest.
- The PostToolUse hook's context text no longer says "no action needed" about
  auto-annotations; it states the suggestion semantics and the confirm command.

### Why

A `--hook-auto` line-match proves a change *touched* the defect's location; it
was never evidence the change *fixed* the defect, and `sync` closed entries on
those annotations without asking. On 2026-08-16 an entry whose body explicitly
said it was being left `[open]` (the sweep that produced it covered one repo
only) was auto-annotated because a commit edited its cited line — the next
`sync` would have flipped knowingly-unfinished work to `[fixed]`, silently. It
was caught and reverted by hand; a second, substantively-correct false
annotation the same evening had already gone unnoticed for the same reason.

The asymmetry that drives the design: a missed annotation costs one command, a
wrong flip loses tracked work. So inference now suggests, and only a human or a
model that has read the entry closes.

## [2.5.0] - 2026-08-14

### Added

- **`codex-description:` frontmatter key on `commands/*.md`** — the generator
  (`scripts/gen-codex-skills.sh`) now prefers it over `description:` when
  building `codex-skills/`, falling back when absent. The two surfaces have
  different jobs: a slash command is invoked BY NAME, so its `description:`
  is a terse picker label; a Codex skill is MODEL-ROUTED, so its description
  is the only routing text the model chooses from. All 13 commands now carry
  hand-written when-to-use / when-NOT-to-use routing text naming the
  confusable siblings (log vs defer vs promote, annotate-pr vs
  annotate-commit, sync vs the annotate commands) and the hard boundaries
  (`--pick` never `--all`; never hand-edit the ledger; sync closures are not
  reversible). Before: 0 of 13 generated descriptions carried any
  when-to-use text, median 115 chars. The fix is at the generator, so the 13
  generated files stay regenerable (2026-08-12 prompt-audit finding 1).

## [2.4.0] - 2026-08-14

### Added

- **`annotate-commit --force`** — overrides the new already-merged guard
  (below) for the rare legitimate case of retroactively annotating an
  already-merged fix from a branch.

### Fixed

- **`annotate-commit` can no longer arm a false-close with a commit that
  predates the fix.** The command defaults to `HEAD`, and sync's ancestor
  closer flips an entry on ANY annotated SHA that reaches the default
  branch — so running `annotate-commit` on a fresh branch BEFORE committing
  the fix annotated the tip you branched from, and the entry closed as
  `[fixed]` while the actual fix sat uncommitted (reproduced live 2026-08-12
  in agent-config; the branch-then-fix ordering is exactly what
  `/found-issues:fix` prescribes, and a mis-annotation was unrecoverable
  through supported means). A target that is already an ancestor of the
  default branch is now rejected (exit 2) with guidance — but ONLY when the
  current branch is not the default branch: a fresh commit made directly ON
  the default branch is its own ancestor yet genuinely is the fix landing,
  so the direct-to-main flow and the post-commit `--hook-auto` path are
  unaffected. Four regression tests pin the guard, the `--force` escape,
  and both non-firing shapes.

## [2.3.2] - 2026-08-14

### Fixed

- **Stale documentation references retargeted** (comment/docs-only; no
  behavior change):
  - `docs/versioning.md` cited `FI_VERSION` "(line 9)" — the constant had
    drifted to line 31 through four releases of header changes. Now cited by
    symbol (`the readonly FI_VERSION line`), matching the fix already applied
    to `docs/statusline-integration-contract.md`.
  - `docs/versioning.md` release-checklist step 8 still instructed a manual
    post-merge `git tag` + push, although `.github/workflows/release.yml`
    (PR #113) has auto-cut the tag and GitHub Release ever since. The step is
    now "verify via `gh release list`", with the manual command kept only as
    the fallback for a disabled/failed workflow.
  - Ten comments inside code moved to `lib/` by the v2.2.5–v2.2.9 §12 split
    still said "at the top of this file" (or "top of file") for the READ-LOOP
    GUARD block and `fi_script_dir`, both of which stayed in
    `bin/found-issues` — the ledger entry counted four; the sweep found ten
    (`lib/annotate.sh` ×4, `lib/resolve.sh` ×2, `lib/sync.sh`, `lib/defer.sh`,
    `lib/promote.sh`, `lib/codex-hooks.sh`). All now point at
    `bin/found-issues`. Deferred until after the final extraction PR on
    purpose: editing comment text mid-split would have broken the
    byte-identical-move proof the extraction PRs relied on.

## [2.3.1] - 2026-08-14

### Fixed

- **A queued push-to-main CI matrix can no longer be displaced by a later
  push.** `cancel-in-progress: false` (the #132 fix) protects a *running*
  matrix, but GitHub keeps at most one *pending* run per concurrency group —
  a third push cancelled the queued one before it started. Observed
  2026-08-12: the docs-only #147 push displaced the queued v2.2.7 matrix with
  zero jobs run, while the replacement run skipped every bats job via the
  path filter and `ci` reported success — main showed green having never run
  bats on macOS or Windows for v2.2.7. Push runs now get a per-SHA
  concurrency group (`-${{ github.sha }}` suffix), so every push owns its own
  group and nothing ever queues behind anything. PR runs keep per-ref
  grouping so fix-up commits still cancel stale PR runs.
  `tests/ci-workflow.bats` pins the expression.

## [2.3.0] - 2026-08-14

### Fixed

- **`sync` no longer tombstones a path just because it is absent from disk.**
  Filesystem absence is not evidence an issue was fixed. An entry's path can be
  absent because it was never a file at all (abstract locations such as
  `workflow/release-process`), because it is gitignored, or because someone
  deleted it in a dirty worktree without committing — and each of those
  false-closed live entries, including `[!]` criticals. Git is now the oracle:
  a tombstone fires only when the path is absent from the current `HEAD` tree
  **and** git has history for it, i.e. a committed removal. Every ambiguous
  case — no repo, no commits, still tracked in `HEAD`, never tracked at all —
  leaves the entry `[open]`. Failing closed costs a stale entry; failing open
  cost a permanently lost one, since nothing reopens a `[fixed]` entry.
  Reported in #151.
- **`found-issues sync --help` ran a full mutating sync.** `cmd_sync` parsed no
  arguments, so every flag was silently ignored and a user reaching for help
  instead performed an irreversible closure pass. Unknown options are now a
  hard error (exit 2) that writes nothing, and `--help` prints usage. Reported
  in #151.

### Added

- **`sync --dry-run`** — report what would be closed, demoted or renamed and
  write nothing. Sync is irreversible and runs unattended at `SessionStart`, so
  it needed a way to look before it leaps. Requested in #151.

## [2.2.9] - 2026-08-12

### Fixed

- **Final step of the tracked §12 split: `bin/found-issues` 1,464 → 335
  lines, and the `loc-override` marker is gone.** The shared annotate engine,
  the `annotate-pr`/`annotate-commit` subcommands, `sync` and `promote` moved
  into four new `lib/` files (`annotate.sh` 452, `annotate-commands.sh` 251,
  `sync.sh` 307, `promote.sh` 181). Pure move as before: every extracted body
  diffs byte-identical against its origin range, the CLI's own diff is only
  the added `source` lines, and the function inventory is unchanged at 106.
  With the CLI under the 500-line signal the marker in its header — which was
  always labelled "size overage is TRACKED, not justified" — no longer has
  anything to suppress, so it is deleted rather than re-worded, closing the
  loc-validator entry the way it was always meant to close.

## [2.2.8] - 2026-08-12

### Fixed

- **`sync` no longer closes an entry just because its file got shorter.**
  The tombstone probe treated a cited line past end-of-file as a closure, so
  any `[open]` entry false-closed as soon as its file shrank below that line —
  even though a line count says nothing about whether the issue was fixed,
  only that the file changed shape. Because `SessionStart` runs `sync`
  unattended and the summary never named the closed entry, the flip happened
  with no user action and no visible signal; and since no supported command
  reopens a `[fixed]` entry, a false close that reached the default branch was
  permanent. Hit repeatedly during the tracked §12 split, where
  `bin/found-issues` shrinking 5,209 → 3,443 lines closed the loc-validator
  entry cited at `:4811` while the file still stood at 3,443 lines against a
  500 signal. A present-but-shorter file is now treated as line drift and the
  entry stays `[open]`. Closure still fires when the file is genuinely missing
  or renamed — the rename check is untouched — since those are the only
  signals that actually relate to the entry.

## [2.2.7] - 2026-08-12

### Fixed

- **Third step of the tracked §12 split: `bin/found-issues` 2,558 → 1,466
  lines.** `help`/`version`, the deferred-touch nudge, and the ledger
  read/write commands (`log`, `defer`, `resolve`, `promote-deferred`, `list`,
  `status`) moved into six new `lib/` files, none over 255 lines. Pure move as
  before: every extracted line byte-identical to its origin in 2.2.6, the CLI's
  only remaining change is the six `source` lines, and the function inventory
  across the affected files is unchanged at 29 definitions.

  One group remains — the shared annotate engine, `annotate-pr`,
  `annotate-commit`, `sync` and `promote` — which takes the CLI to roughly 330
  lines and finally clears the 500 signal.

- **`docs/statusline-integration-contract.md` pointed at a line number that no
  longer existed.** It cited `bin/found-issues` "line ~971" for the segment
  branch of `cmd_status`; that line had already drifted through several
  releases, and `cmd_status` now lives in `lib/list-status.sh`. Cited by symbol
  instead, so it cannot drift again. The same defect in `docs/versioning.md` is
  tracked in `docs/found-issues.md` rather than fixed here — it is not in this
  diff's blast radius.

## [2.2.6] - 2026-08-12

### Fixed

- **Second step of the tracked §12 split: `bin/found-issues` 3,443 → 2,558
  lines.** One contiguous block — `uninstall`, `archive`, `doctor`,
  `install/uninstall-codex-hooks` and `install/uninstall-fi-alias` — moved into
  five new `lib/` files, none over 351 lines. Same discipline as v2.2.5: a pure
  move, every extracted line byte-identical to its origin in 2.2.5, and the
  CLI's only remaining change is the five `source` lines. Function inventory is
  unchanged at 46 definitions across the affected files.

  The `loc-override` marker stays until the CLI is actually under 500; two
  groups remain (help + the ledger read/write commands, then the annotate
  engine + sync + promote), which take it to roughly 310 lines.

## [2.2.5] - 2026-08-11

### Fixed

- **`bin/found-issues` was 5,209 lines against a 500-line refactor signal.**
  The statusline family — install, the `--target <path>` bash/node/python
  backends, the doctor probes and both uninstall paths — moved out of the CLI
  into four new `lib/` files, taking the CLI to 3,443 lines. First step of the
  tracked §12 split; the `loc-override` marker stays until the remaining
  `cmd_*` groups follow, because it is what keeps the hook from blocking
  unrelated PRs in the meantime.

  **A pure move: no renames, no signature changes, no cleanups.** Every
  extracted line is byte-identical to its origin in 2.2.4, and the CLI's only
  remaining change is the four `source` lines. Function order is preserved
  even where the CLI had interleaved the family with `cmd_doctor`
  (`cmd_install_statusline_inline`/`_append` sat below it and keep their
  relative position in `statusline-install.sh`). Behavior is unchanged, which
  is the point — the 750-test suite is only a meaningful oracle for this
  refactor if nothing but line addresses moved.

  `lib/` was already the split mechanism and needs no packaging change: the
  plugin cache copies the whole repo, and `tests/source-guards.bats` already
  scanned `lib/*.sh` for the READ-LOOP GUARD convention precisely so a
  scheduled extraction could not quietly move code out of enforcement scope.

## [2.2.4] - 2026-08-11

### Fixed

- **`log` rejected the line-range locations the parser had just learned to
  read.** v2.2.3 taught `fi_parse_entry`, `fi_entry_loc` and `--pick` to
  round-trip `path:23-49`, but `cmd_log`'s line-spec guard predated range
  support and kept refusing the same shape. The parser and the writer therefore
  disagreed about what a valid location is: an agent that spotted a multi-line
  symptom had to either narrow it to a single line or hand-edit the ledger —
  and hand-edited entries are exactly the pre-guard shape v2.2.3 had to rescue.
  Not a regression; the guard had always behaved this way.

  `log` now accepts `^[0-9]+(-[0-9]+)?$`, matching the parser's `re_path_line`.
  Ranges that are not strictly increasing are rejected at the writer, since
  both `49-23` (a typo) and `10-10` (a single line wearing range syntax) would
  otherwise round-trip as valid-looking locations. Comma, alpha-suffixed and
  multi-dash specs (`10,85`, `42abc`, `10-20-30`) are still rejected, and
  abstract topics with a non-numeric colon suffix are untouched.

  The range is rejoined only when the entry line is rendered, mirroring
  `fi_entry_loc`. The **dedup key deliberately keeps the numeric start**,
  because the dedup scan builds an existing entry's key from `fi_parse_entry`'s
  `line` — also the numeric start. Rendering the full range into the key
  instead would have made a re-logged range entry miss its own twin and
  silently duplicate it on every log.

- **Auto-annotation missed line-range entries whose body overlapped a changed
  hunk.** `fi_line_matched` tested only a range entry's START line against the
  diff's old-side hunks, so an entry at `path:23-49` did not match a hunk
  touching lines 30-40 — the start sits outside it while the body plainly
  overlaps. Introduced as a deliberate scope limit in v2.2.3, which split
  `:23-49` into a numeric start plus `line_end` precisely so the three
  arithmetic consumers of `line` stayed correct without change; overlap was
  left out as gold-plating.

  It failed SAFE — a missed auto-annotation, never a wrong one — and `--pick`
  was unaffected, so this was a reachability gap rather than a correctness bug.
  `fi_line_matched` now takes `line_end` as a fourth argument and tests hunk
  overlap (`start <= hunk_end && end >= hunk_start`), falling back to the
  identical single-line comparison when `line_end` is empty. A non-numeric or
  inverted end degrades to the start-only test rather than feeding garbage to
  `(( ))`.

## [2.2.3] - 2026-08-11

### Fixed

- **Entries whose location is a line range were unreachable by every annotate
  path.** `fi_parse_entry` accepted only `^[0-9]+$` as a line spec, so
  `path:23-49` matched neither location regex and parsed to `path='' line=''`.
  `fi_entry_loc` returns 1 on an empty path, so such entries never entered the
  `--pick` candidate list: `--pick` reported "no `[open]` entry matches" for an
  entry plainly present in the file, reading as user error rather than a parser
  limit. `log` rejects range specs, so the stranded entries are ones written
  before that guard, by hand, or by another repo's ledger — the orchard ledger
  is 6-of-11 range-form, and v2.2.2 parsed 0 of its 7 range entries.

  PR and commit flips were **not** affected: `fi_parse_entry` emits `prs=` from
  the annotation tail independently of path parsing, and sync gates the flip on
  `$e_prs` rather than `$e_path`. The impact was unreachability, not data loss.

  `line` stays a NUMBER — the range start — with the end in a new `line_end`
  field, rather than holding `23-49` verbatim. Three consumers evaluate that
  field arithmetically (the `10#` coercion in `fi_entry_to_json`, sync's
  tombstone `-lt` probe, and `fi_line_matched`'s `(( ))`), and bash silently
  evaluates `"23-49"` as the subtraction **-26** — a verbatim range would have
  emitted `"line":-26` in `--json` and exited 0. Splitting the field leaves all
  three sites correct untouched, and a location-reconstruction site that forgets
  to rejoin degrades to "no match" (the visible failure that already existed)
  instead of a silently wrong number.

  `--json` gains a `"line_end"` key, `null` for single-line entries. `"line"` is
  unchanged for every existing consumer.

- **`doctor` reported a healthy CLI while the session ran a stale binary.** It
  printed a bare `CLI: <path>` without comparing it to the *installed* plugin
  version. Claude Code injects a version-pinned plugin bin dir at session start,
  so a session started before a release keeps resolving the old version for its
  entire life (`installPath` said 2.2.2 while `$PATH` still had
  `.../found-issues/2.2.0/bin`). Two concurrent sessions ran 2.2.0 for hours
  after v2.2.1 shipped the read-loop data-loss fix, including 2.2.0's
  SessionStart auto-sync — doctor would have called that healthy, and it is the
  one command whose whole job is catching this class. The version directories
  accumulate rather than prune, which is why a stale path resolves quietly
  instead of failing loudly.

  The advice is direction-aware: a cache-resident CLI on the wrong version is
  told to restart the session, while a dev checkout — legitimately ahead of the
  installed plugin — is told it is outside the plugin cache. Silent no-op when
  there is no plugin manifest (CI, non-plugin installs) or no `jq`.

## [2.2.2] - 2026-08-11

### Fixed

- **A push landing on main could silently void the previous push's multi-OS
  verification.** `cancel-in-progress` was unconditional, so a commit landing
  while an earlier commit's matrix was still running cancelled it. The cancelled
  run's `ci` correctly reports failure, but the *newer* run owns the branch
  head's status — and when that newer push is docs-only, the path filter skips
  every job and `ci` reports success. Main then reads green having never run
  bats on macOS or Windows.

  Hit during the v2.2.1 release: a one-line ledger flip (#130) merged two
  minutes after the fix (#129) and cancelled its matrix mid-run. v2.2.1 was
  verified only because the run was re-triggered by hand.

  Push events no longer cancel; pull-request events still do, which is where
  fix-up commits arrive in quick succession and stale results are pure waste.
  This restores the quality floor the OS-matrix comment already promised: every
  commit that lands runs all three OSes.

  Fixing it at the aggregator instead was considered and rejected — `ci` already
  treats `cancelled` as blocking, so it was never the defect, and failing it on
  *skipped* bats would break the legitimate docs-only skip the path filter
  exists to provide. `tests/ci-workflow.bats` now guards both properties.

- **The SessionStart hook gave no way to tell which CLI it ran.** `FI_BIN`
  resolves to a `found-issues` on PATH — the *installed* plugin — before the
  co-located `FI_BIN_DIR` binary, so running the hook from a source checkout
  silently exercises the installed version: a local change looks like it had no
  effect, and a bug just fixed looks unfixed. This produced two false "no bug
  here" readings while investigating v2.2.1.

  `FOUND_ISSUES_DEBUG_BIN=1` now prints the resolved path to stderr. Resolution
  order is deliberately unchanged (PATH-first is correct for installed users);
  the override remains `FOUND_ISSUES_BIN`.

## [2.2.1] - 2026-08-11

### Fixed

- **Five shipped commands silently dropped the ledger's last entry when the
  file lacked a trailing newline.** `read` returns non-zero on a final partial
  line, so `while IFS= read -r line` never runs its body for it and the rewrite
  loses that entry. Verified by driving v2.2.0: a 2-entry ledger became 1 after
  `defer`, after `sync`, after `annotate-commit`, after `promote-deferred`
  (through `fi_promote_entry_to_open`), and after `log` (see the next entry).
  Each reported success — `defer` printed `Deferred 1 entry.` and exited 0.

  `sync` was the worst case — `SessionStart` runs it automatically, so the loss
  happened with no user action and no output saying anything was removed.
  Hand-edited ledgers and some editors produce exactly this file shape.

  All ledger-rewriting loops now carry the `|| [[ -n "$line" ]]` guard that
  `resolve` shipped with in v2.2.0 (`defer`, `sync`, `promote-deferred`, and
  both annotation rewrites).

- **`log` dropped the last entry when it touched a `[deferred]` entry.** The
  same defect in `fi_append_touch` (`lib/parse-entries.sh`), reached when a
  `log` call matches a deferred entry's dedup key and appends to its
  `(touched: ...)` annotation. Found by extending the sweep past
  `bin/found-issues` — a CLI-only fix would have shipped this one intact.
  `fi_increment_defer_cycle` is guarded alongside it: today it is safe only
  because `cmd_defer`'s own guarded rewrite normalizes the file first, and
  depending on a caller's side effect is not a safety property.

- **`annotate --pick` and `promote`'s listing missed a final entry with no
  trailing newline.** These loops scan rather than rewrite, so no data was lost,
  but the same input shape made the last entry unpickable (`--pick` reported "no
  `[open]` entry matches" for an entry plainly present) and omitted it from
  `promote`'s branch-only listing. Guarded alongside the rewrites, so a pick
  cannot select an entry the rewrite would then drop.

- **The guard is now enforced at author time, not just tested per command.**
  `tests/source-guards.bats` parses `bin/found-issues`, `lib/`, `hooks/` and
  `scripts/`, and fails CI with the `file:line` of any file-fed read loop
  missing the guard. Here-strings are exempt unconditionally (bash appends a
  trailing newline); process substitution is exempt only for producers known to
  emit newline-terminated output — today just `fi_entries`, which is awk. It is
  not safe in general: `< <(cat "$file")` hands a missing trailing newline
  straight through, so the check still requires a guard there. The rationale
  now lives in one place (the
  `READ-LOOP GUARD` note at the top of the CLI) instead of being restated per
  site.

  Scanning `lib/` is deliberate, not incidental: the scheduled extraction of
  the `cmd_*` groups out of `bin/found-issues` would otherwise move code out of
  the check's scope as it moved.

## [2.2.0] - 2026-08-11

### Added

- **`found-issues resolve <match> [--verified ai|human]`** — the serialized
  `[open]` → `[fixed]` flip, appending `(verified: ...) (fixed: <today>)`.
  This is what `/found-issues:sync` Phase 2 now calls. Match semantics and exit
  codes mirror `defer`: `1` no match, `2` usage or ambiguous (candidates are
  printed), `3` already `[fixed]`, `4` the entry carries an active `(PR: ...)`
  and is in-flight work that `sync` will close on merge.

  `resolve`'s rewrite loop is guarded with `|| [[ -n "$line" ]]`, so a ledger
  whose final line lacks a trailing newline keeps that entry. The shipped
  `defer`, `sync` and `annotate-commit` rewrites are **not** guarded and do
  drop it — verified by probe, and logged as a critical entry in
  `docs/found-issues.md` rather than fixed here, since it is a pre-existing
  repo-wide pattern across ~10 read loops.

- **`found-issues promote --apply --from <branch>`** — the transactional import
  path for `/found-issues:promote`. Run on the target branch (freshly cut from
  the default branch), it reads the source branch's ledger with `git show` and
  appends its `[open]` entries **verbatim**. Verbatim matters: re-logging with
  `log` would stamp today's date, resetting entry age and corrupting the
  stale-entry counts that drive the statusline and the sync nudges. Idempotent,
  and `[fixed]` / `[deferred]` entries are deliberately left behind.

### Fixed

- **The shipped command docs no longer instruct agents to hand-edit the ledger.**
  `commands/sync.md` Phase 2 step 4 told the agent to "edit the file: change
  `[open]` → `[fixed]` and append `(verified: ai) (fixed: YYYY-MM-DD)`", and
  shipped `Edit` in its `allowed-tools`. `commands/promote.md` step 5 told it to
  "append the entries to `docs/found-issues.md` (use `Edit` or `Write`)". Both
  are exactly the unserialized direct write the CLI exists to prevent: lost
  writes under concurrent sessions, format drift, guard bypass. Agents following
  the shipped docs were doing the wrong thing by the book. Both now call the CLI,
  and `Edit` / `Write` are dropped from both `allowed-tools` lists. Reported in
  #124.

## [2.1.3] - 2026-08-11

### Fixed

- **Legacy `Repo:path[:line]` locations are selectable again.** Ledger entries
  whose location uses the multi-repo colon shape
  (`LendMatrix-svc:src/services/foo.ts:42`, `LendMatrix-svc:node_modules/dotenv`)
  parsed with an *empty* path, because the location charsets exclude `:`.
  `fi_entry_loc` rejects an empty path, so these entries never entered the
  `--pick` candidate list and could not be closed through `annotate-pr` /
  `annotate-commit` at all — the only workaround was editing the ledger by
  hand, which the command-only discipline forbids. `log` writes the shape
  verbatim, so the CLI produced entries it could not then select. The parser
  now accepts the shape, splitting a trailing all-numeric segment off the last
  colon as the line number.

  The repo prefix stays *inside* the parsed path deliberately. Exposing the
  bare sub-path would make it look repo-relative to every caller that resolves
  paths against this repo. Two such callers are now explicitly guarded: `sync`
  skips the tombstone probe for any `:`-bearing path, since a repo-prefixed
  path can never resolve here and probing it would have made this the fifth
  member of the `~`/`$VAR`, glob, directory and whitespace false-closure
  family; and auto-annotate skips them too, because its comparison uses glob
  suffix tolerance, so a local `services/foo.ts` would otherwise match
  `LendMatrix-svc:src/services/foo.ts` and false-flip a foreign-repo entry on
  merge while wearing a plausible-looking annotation. Explicit `--pick` still
  selects them by exact location, which is the point of the fix.

  Abstract topic locations such as `topic:with:colons` are unaffected: the new
  branch only engages when the text after the first colon looks path-ish
  (contains `/` or `.`), the same heuristic the tombstone probe already uses.

  Reported in #123.

## [2.1.2] - 2026-07-31

### Fixed

- **Sync no longer tombstones entries whose path contains spaces.**
  `fi_parse_entry` takes the first whitespace-delimited token as the path — it
  has to, since the location field also carries `path symbol ~1982-1989`
  forms — so an entry citing a file whose name contains spaces
  (`docs/handoff/HO production env setup.md:88`) silently became a different,
  non-existent path (`docs/handoff/HO`) and was false-closed on every sync
  pass, *even though the cited file was present*. `log` creates such entries
  itself (the `*/*` location branch takes the value verbatim), so no
  hand-editing was needed to hit it. Reproduced live in a consumer ledger,
  where it closed a critical credential-exposure entry whose credential was
  still unrotated — caught only because that flip happened to sit uncommitted
  and was inspected before a reset. The tombstone probe now recovers the
  untruncated location from the raw entry line and re-probes before declaring
  a closure; the parser is deliberately unchanged, so dedup keys and
  `path symbol ~range` forms behave exactly as before. Fourth member of the
  same family as the `~`/`$VAR`, glob-token and directory guards.

## [2.1.1] - 2026-07-27

### Fixed

- **Sync no longer tombstones entries whose path is an existing
  directory.** The tombstone probe used `[[ ! -f ]]`, so an entry citing a
  directory (`.git/worktrees`, `src/utils`) read as "file missing" and was
  false-closed on every sync pass — reproduced live in a consumer ledger:
  a fresh directory-path entry flipped twice within minutes of landing,
  each hand-repair lost to the next pass. The probe is now `[[ ! -e ]]`,
  and the line-past-EOF check only runs for regular files (a directory
  cited with a line number is never line-probed).

## [2.1.0] - 2026-07-24

### Added

- **`annotate-pr` accepts cross-repo refs: `annotate-pr org/repo#N`.** An
  entry fixed by a PR in a different repo (e.g. an upstream plugin fix for
  a consumer-ledger entry) was un-annotatable — the CLI accepted only a
  numeric PR and resolved `org/repo` from the CWD repo — even though sync
  fully supports reading `org/repo#N` refs. Cross-repo refs require
  `--pick`: file-level auto-matching compares the PR's touched files
  against this repo's entry paths, which is meaningless when the PR lives
  in another repo's tree. Verification runs `gh pr view N --repo org/repo`.

## [2.0.2] - 2026-07-24

Two silence fixes in `status`, both hit live in a consumer session right
after a ledger was cleaned to zero open (silence read as a broken CLI).

### Fixed

- **`status --format=plain` printed nothing when a ledger exists with zero
  open entries.** It now prints `0 open` so a clean ledger is
  distinguishable from a failed invocation. The two neighboring contracts
  are unchanged and now pinned by tests: no-ledger plain stays silent
  (scripted use against repos that never adopted a ledger), and segment
  stays empty at zero (statusline quiet-at-zero).
- **`status --help` printed nothing and exited 0.** The flag fell into the
  status arg-loop's catch-all `shift`, leaving the default segment format
  to render — empty at zero open. `-h`/`--help` now print the usage text.

## [2.0.1] - 2026-07-20

Two false-flip fixes, both reproduced live in a consumer ledger the day
v2.0.0 shipped (four false closures of one entry in a single day).

### Fixed

- **Sync tombstoned `~`- and `$VAR`-prefixed locations on every run.** The
  tombstone probe guarded absolute (`/…`) and glob paths but not
  home-relative or env-var forms, so entries citing machine state outside
  the repo (`~/.claude.json`, `$HOME/.config/…`) were probed as
  repo-relative literals, always missed, and were closed as
  `(closure: tombstone)` at every sync — including the post-bash
  dispatcher's auto-sync, which re-closed hand-repairs within seconds.
  Such locations are now never filesystem-probed.
- **Annotation tokens quoted inside symptom text drove flips.** PR/commit
  annotations were extracted from the whole entry line, so a symptom that
  narrated another fix ("earlier repair shipped as `(commit: abc1234)`
  but…") flipped THIS entry when that artifact landed. Flip-driving
  annotations (`PR`, `PR-closed`, `commit`, `commit-stale`) are now read
  only from the entry's trailing annotation run (`fi_annotation_tail`);
  mid-symptom mentions are narrative.

## [2.0.0] - 2026-07-20

Dual-harness release: found-issues now installs into OpenAI Codex as well
as Claude Code, sharing one ledger, one CLI, and one hook set across
both. Paired with a usage diet on the Claude Code side (compressed rules
skill, capped session injection, hook-driven auto-annotation) that cuts
per-turn token overhead without losing enforcement.

### BREAKING

- **Three PostToolUse hooks merged into one dispatcher.** `hooks/post-pr-create.sh`,
  `hooks/post-git-commit.sh`, and `hooks/post-pr-state.sh` are removed.
  `hooks/post-bash-dispatch.sh` is now the plugin's only PostToolUse(Bash)
  hook and routes internally (PR-create annotate, commit annotate,
  merge/close/reopen background sync) — `hooks/hooks.json` registers 5
  hooks instead of 7. Anything referencing the old hook script paths
  directly needs to update; `FOUND_ISSUES_POST_PR_STATE` keeps its
  existing meaning as a route-scoped opt-out on the merged hook.
- **`annotate-pr` / `annotate-commit` exit 3 on ambiguous candidate lists**
  (previously exit 0). When a file-level match is ambiguous, the CLI
  prints the candidate list and a `--pick`/`--all` suggestion instead of
  annotating, and now signals that with exit 3 rather than a false
  success. Scripts or CI checking these subcommands' exit codes must
  treat 3 as "needs a `--pick`/`--all` re-run," not success.
- **Hook-driven auto-annotation is on by default.** The post-bash
  dispatcher now writes `(PR: org/repo#N)` / `(commit: <sha>)` directly
  for line-matched entries after `gh pr create` / `git commit`, instead
  of only prompting Claude to run the annotate command. Set
  `FOUND_ISSUES_AUTO_ANNOTATE=off` to restore the pre-2.0 prompt-only
  behavior verbatim (moved into the hook as a legacy fallback path).

### Added

- **Codex plugin support.** found-issues installs into OpenAI Codex
  alongside Claude Code, sharing one ledger, one CLI, and one hook set.
  - **Skills.** `codex-skills/fi-<name>/SKILL.md` — one generated skill
    per `commands/*.md`, produced by `scripts/gen-codex-skills.sh` (Claude
    slash syntax like `/found-issues:log` rewritten to Codex's `$fi-log`
    `$`-mention sigil) and kept in sync by `tests/codex-skills-drift.bats`.
    `.codex-plugin/plugin.json` is the Codex manifest (mirrors the Claude
    one; points `skills` at `./codex-skills`).
  - **Hooks install via `found-issues install-codex-hooks`.** Codex 0.144.5
    removed `plugin_hooks`, so the manifest's `hooks` pointer is inert on
    Codex — hooks are instead merged into Codex's user-level
    `$CODEX_HOME/hooks.json` by `install-codex-hooks` (and removed by
    `uninstall-codex-hooks`, which touches only found-issues' own entries).
    Each installed hook command is prefixed `env FOUND_ISSUES_HARNESS=codex`
    so it self-identifies without relying on `PLUGIN_DATA`.
  - **Harness adapter.** `lib/harness.sh` detects the running harness
    (`FOUND_ISSUES_HARNESS` override, else `CLAUDE_CODE_ENTRYPOINT` vs
    `PLUGIN_DATA`) and formats hook output for it: plain stdout on Claude
    Code (legacy contract), and the **`hookSpecificOutput` envelope** on
    Codex — `{hookSpecificOutput: {hookEventName, additionalContext}}` with
    `hookEventName` set to `PostToolUse` or `SessionStart` — the shape
    Codex 0.144.5's hook-output JSON Schema requires (a flat
    `{additionalContext}` is dropped). `hooks/session-start.sh` injects the
    rules-skill body into Codex context (Codex has no auto-loaded-skill
    mechanism), rewritten through the same `lib/codex-rewrite.sh` the skill
    generator uses, plus the same `[open]`-entry injection Claude Code gets.
  - **Env vars.** `FOUND_ISSUES_HARNESS` (`claude`|`codex`) forces the
    harness; `FOUND_ISSUES_CODEX_HOME` overrides the `$CODEX_HOME` default
    (`$HOME/.codex`) that the install/uninstall commands target.
- `--hook-auto` flag on `annotate-pr` / `annotate-commit`: a stricter
  auto-annotation mode used by the post-bash dispatcher — only annotates
  entries whose cited line falls inside the PR/commit diff's changed
  ranges, and only when unambiguous.
- New env vars: `FOUND_ISSUES_AUTO_ANNOTATE` (default `on`; `off` reverts
  to legacy prompt-only), `FOUND_ISSUES_AUTO_ANNOTATE_MAX` (default `3`;
  mass-touch guard — a sweep PR/commit line-matching more than this many
  entries auto-annotates none of them and surfaces all as candidates),
  `FOUND_ISSUES_SESSION_INJECT_MAX` (default `15`; caps how many `[open]`
  entries SessionStart injects into context — criticals always injected
  in full, newest non-criticals fill the rest, the remainder summarizes
  as a count line).

### Changed

- `skills/rules/SKILL.md` compressed from ~8.6KB to ~3.7KB — the
  always-on injection budget that ships on every session on both
  harnesses. Same rules content, denser prose.
- Docs caught up with the dispatcher consolidation: `docs/architecture.md`
  and `docs/configuration.md` now describe 5 registered hooks (not the
  stale 7/8) with `post-bash-dispatch`'s internal routes spelled out, plus
  a new "Harness adapters" section in `architecture.md` and a
  harness-agnostic note in `docs/modes.md`. `commands/doctor.md`'s
  dangling `/found-issues:doctor-statusline` reference now points at the
  real `found-issues doctor-statusline` CLI command. `docs/faq.md` gets a
  shared-ledger entry and drops the "Codex isn't supported" answer.
  `README.md` and `AGENTS.md` document the Codex install path.

## [1.7.1] - 2026-07-10

### Fixed

- `install-statusline --target` (bash): the segment block now lands AFTER
  the host script's stdin-capture line (`var=$(cat)`) and references the
  host's actual variable name — previously it was always inserted at the
  preamble, so `${input:-}` was empty at execution time and cwd resolution
  silently degraded to the `CLAUDE_PROJECT_DIR` fallback (the v1.5.6
  env-first bug, reintroduced for custom bash targets). Scripts that emit
  output before reading stdin keep the old placement.
- `doctor` runtime probe: cwd JSON-escaping now uses the shared
  `fi_json_escape` (tab/CR coverage) instead of a diverged inline copy.
- `help`: the `log` entry no longer advertises the opt-in `/fi` alias
  unconditionally.

### Changed

- `commands/fix.md`: commit granularity clarified (one commit per entry,
  or per file-group when entries share files).

## [1.7.0] - 2026-07-10

### Added

- `/found-issues:fix` command: works through `[open]` entries with a
  verify → triage → gate → fix → ship procedure. Re-verifies every entry
  against current code, buckets them (already-fixed / auto-fixable /
  needs-decision / not-code-fixable), gates on approval (`--auto` runs the
  auto-fixable bucket without the gate), fixes on a dedicated branch with
  one commit per entry, and ships a PR annotated via `annotate-pr --pick`
  (never `--all`). Deferred entries are surfaced ("worth un-deferring?")
  but never fixed. The final report is a fixed scannable format:
  scoreboard line + per-fix Before/After snippets + one-line evidence.
- `found-issues list [--status=open|deferred|fixed|all] [--json]`
  subcommand: conflict-aware entry listing (default: open). `--json`
  emits structured entries (`line_no`, path, line, symptom, suggested,
  annotations, `mute_until`, raw) with no new dependencies — JSON is
  hand-rolled, bash 3.2 safe.
- Parse layer: `fi_json_escape` / `fi_json_str` / `fi_entry_to_json`
  helpers and an optional numbered mode on `fi_entries` (the 2-arg form
  is byte-identical, statusline contract untouched).

## [1.6.0] - 2026-07-09

Zero-open-issues release: closes all 23 `[open]` entries from the 2026-07-09 audit of `docs/found-issues.md` — counter correctness, sync/annotate integrity, hook coverage gaps, CI filter holes, and doc-vs-code drift.

### Added
- `annotate-pr --pick <path:line>[,<path:line>...]` — annotate exactly the selected entries by location token, independent of file-level matching (a fix can land in a different file than the symptom; the picks apply even when the PR file-list fetch fails). Unknown picks are reported, never silently dropped. A pick matching SEVERAL co-located entries (same path:line, different symptoms) is refused with the collision listed — the extended form `--pick "<path:line> — <symptom fragment>"` selects between them (extended picks are never comma-split, which also covers comma-containing paths).
- `annotate-pr --all` — explicitly annotate every file-level match, for PRs that genuinely address every candidate (e.g. a release PR sweeping all open entries).
- `annotate-commit` gets the same selection machinery (`--pick`/`--all`, extended picks) — both commands now run one shared annotate engine, so the ambiguity guard cannot drift between them.

### Changed
- `annotate-pr` / `annotate-commit` no longer auto-annotate ambiguous matches. File-level matching alone over-annotates: a PR touching a hot file tagged every `[open]` entry citing that file, and sync then false-flipped them all to `[fixed]` on merge (production hit 2026-07-09: `annotate-pr 102` tagged 12 entries, 3 actually fixed, 9 manually de-annotated). Now a candidate auto-annotates only when NONE of the touched files it matches is also matched by another `[open]` entry; contested candidates are listed with locations + symptoms for symptom-level selection via `--pick`/`--all`. Two guard details that fell out of adversarial review: an entry matching several touched files is compared against its FULL match set (first-match grouping would let two entries sharing a file partition into separate "unambiguous" groups), and entries already annotated with the same reference still count as competitors (a plain re-run after an explicit `--pick` must not auto-annotate the deliberately-excluded sibling). The slash commands instruct the invoking agent to compare symptoms against the diff before picking.
- SessionStart context injection now fences the `[open]` entries as quoted untrusted DATA (code fence + explicit "not instructions" preamble). Entries come from the committed file of a possibly-cloned repo and were interpolated verbatim next to imperative directives — an indirect prompt-injection channel for any hostile repo. The entry grammar (`fi_entries` emits only `- [...` lines) guarantees no entry can close the fence early.
- CI paths-filter: `README.md` and `AGENTS.md` no longer skip the test matrix (`tests/docs-consistency.bats` exists precisely to catch their drift), and CHANGELOG-only PRs now run `version-check` via a new `meta` filter instead of skipping the one job built to validate the CHANGELOG.
- The statusline `issues` residual is computed by exclusion (open entries that are neither critical nor in-PR) instead of `total - in_pr - critical`, which double-subtracted entries that were BOTH critical and in-PR and made plain open entries vanish from every rendered counter (verified: 1 critical+in-PR entry + 1 plain open rendered "1 critical · 1 in PR" with no residual).

### Fixed
- `fi_count_stale` no longer mis-anchors on ISO dates inside symptom text: the greedy `^- \[open\].*<date>` regex captured the LAST space-flanked date in the line, so a fresh entry mentioning an old date counted stale and a stale entry mentioning a fresh date was missed. The capture is now anchored to the status prefix, like `fi_parse_entry`.
- `fi_count_in_pr`, `fi_count_critical`, and `fi_count_stale`'s demoted-term now count via conflict-aware `fi_entries` instead of raw-file greps, which counted BOTH sides of a merge conflict (verified: critical=2/in_pr=2 while total_open=0 on a conflicted file, contradicting the documented invariant).
- `sync` tombstone line-count uses `awk 'END { print NR }'` instead of `wc -l`, which counts newline characters and undercounts files lacking a trailing newline — an entry citing the LAST line of such a file was falsely auto-flipped to `[fixed]`.
- `fi_parse_entry`'s location charset now matches what `found-issues log` accepts (`[^:[:space:]]+`): paths with characters like `+` (`src/UIView+Ext.swift:42`) previously logged fine but round-tripped with an empty path — dedup silently double-logged, annotate-pr/annotate-commit never matched, tombstone sync never fired. Glob/brace location tokens the wider charset now parses (`tests/*.bats`, `config/{dev,prod}.yml`) are pattern descriptors, not filenames — sync's tombstone check skips them explicitly, since probing them as literal paths always misses and would false-flip the entry at every SessionStart.
- `fi_repo_id` preserves dotted repo names: the `[^/.]+` capture truncated `vercel/next.js` to `vercel/next`, writing wrong slugs into `(PR: ...)` annotations so sync queried the wrong repo. Trailing slashes are stripped first, then a literal `.git` suffix, then the last two path segments are taken verbatim — so pasted-URL remotes like `https://github.com/org/repo.git/` still resolve to `org/repo` (same fix applied to the duplicated regex in `lib/detect-mode.sh`).
- Segment-autosync and `post-pr-state.sh` dispatch the background sync as argv (`"$0" sync` / `"$FI_BIN" sync`) instead of embedding the path in a `bash -c` string — an install path containing a space (e.g. Windows `C:/Users/John Doe/...`) word-split and exited 127 silently, so autosync never fired.
- `fi_find_bash_splice_point` skips `echo`/`printf`/`LINE1=` lines that already reference `__FI_SEG` — they are user placements of the segment, and the multi-branch splice appended a second `${__FI_SEG}` that rendered the counter twice on that line (found during the v1.5.7 verify pass).
- SessionStart self-heal nudge classifier caught up with `fi_statusline_state`: v1.5.6 added the `--cwd` requirement for `installed-fixed` in the CLI, but the hook's inline classifier still only grepped `__FI_DIR`, so v1.0.2–v1.5.5 cd-only canonical blocks classified as fixed and the daily nudge never fired — the v1.5.6 "existing installs migrate automatically" claim was dead for users who never manually re-ran `install-statusline`. Hook-sync regression tests pin the two classifiers together.
- SessionStart custom-target auto-migration now detects v1.5.0–v1.5.5 `--cwd`-less marker blocks (mirroring `fi_target_is_v15x_broken`) and covers bash targets (`*.sh`/`*.bash`, possible since the v1.5.7 bash rewrite path) — previously only v1.4.x POSIX-only node/python blocks self-healed at session start. The canonical `~/.claude/statusline.sh` is explicitly excluded from the target branch: the daily nudge owns it.
- `pre-branch-delete` tokenizes every simple-command segment of the Bash command instead of position-matching the whole string, closing six bypass forms: `git branch --delete NAME`, `git push --delete REMOTE NAME`, `git push REMOTE -d NAME`, multi-branch deletes (`git branch -D b1 b2` guarded only b1), deletes hidden behind an earlier git push/branch in a compound command (`git push origin main && git push origin --delete feature-x`), and value-taking flags shifting the positional slots.
- `pre-commit.sh` validates only the lines a commit ADDS (via `git diff --cached -U0`), not the whole staged file — otherwise historical entries become retroactively subject to rules they predate, and one v1.5.x-era line blocks every future commit of the file. It also ports format-enforcer rule 6: `[fixed]` lines must carry a verification token (`(PR: org/repo#N)`, `(commit: <sha>)`, `(verified: ai|review)`, or `(closure: tombstone)`) — manual `[open]`→`[fixed]` flips committed outside Claude Code previously bypassed exactly the workflow the enforcer blocks.
- Format-enforcer (and the pre-commit mirror) rule 1 strips canonical `(PR: org/repo#N)` annotations before the bare-`PR #N` check — a bare ref coexisting with a canonical annotation previously passed both hooks while staying invisible to sync and the statusline, a pattern `docs/format-spec.md` declares blocked. `[fixed]` lines are exempt from rule 1 in both hooks: they are immutable history per the spec, and a full-file Write must not be blocked by grandfathered lines that were legal when written.
- Docs caught up with the code (7 pages): `configuration.md` (7 registered hooks not 8, per-hook off-switch reality, manual `.git/hooks` pre-commit install replacing the nonexistent `install-precommit` subcommand, `FOUND_ISSUES_AUTO_MIGRATE` + `FOUND_ISSUES_BASH` documented), `architecture.md` (seven lifecycle hooks incl. `post-pr-state.sh` in table + diagram, full 17-subcommand inventory, stop-reminder smart-fire semantics), `format-spec.md` (five missing annotation forms — `(closure: tombstone)`, `(touched:)`, `(defer-cycle:)`, `(reason:)`, `(mute-until:)` — in grammar/table/regex list, stale counter documented as date-stale ∪ demoted, `[deferred]` set-by `defer` subcommand, path:line charset synced to the parser), `faq.md` (uninstall answer rewritten to the ordered two-step), `AGENTS.md` (onboarding paragraph describes the actual first-run hint + daily nudge design), `skills/rules/SKILL.md` (enforcement-scope overclaims qualified: well-formed direct writes pass the enforcer; tombstone detection is file-level only), `statusline-integration-contract.md` (label policy: residual relabels to "other" at ANY non-residual bucket, matching the code the byte-snapshots lock in).

### Internal
- 60 new regression tests (542 total): counter overlap/conflict/anchor cases, no-trailing-newline tombstones, plus-charset round-trip, glob-location tombstone immunity, dotted-repo + trailing-slash annotation, spaced-path autosync dispatch (CLI + hook), `__FI_SEG`-aware splice, the full annotate selection matrix (ambiguity, picks, extended picks, re-run-after-pick, empty-fetch picks, annotate-commit parity), session-start hook-sync classifier parity + v1.5.x migrations + injection fencing, six branch-delete bypass forms, pre-commit rule parity + retroactivity exemptions.
- The branch itself went through an adversarial multi-agent review (4 finder angles, 36 verifier agents) before merge; all 10 confirmed findings are fixed in this release.
- gh test shim: `GH_MOCK_PR_VIEW` rows expand literal `\n` so one row can mock multi-line output (multi-file PR file lists).

## [1.5.8] - 2026-07-09

### Fixed
- `archive` no longer destroys entries that are superstrings of an archived line. The active-file rewrite used `grep -F -v` without `-x`, so an archived line that was a strict prefix of a newer entry substring-matched that entry too — deleting it from the active file without writing it to the archive (unrecoverable). Prefix pairs are structurally producible: `sync` appends `(fixed: <date>)` to the original line, so an entry fixed twice (e.g. re-verified after a revert) forms exactly this shape. Whole-line matching (`-x`) scopes the removal to the archived lines themselves.
- `sync`'s tombstone check no longer probes filesystem paths outside the repo. Entry paths come from the committed `docs/found-issues.md` of whatever repo is open — attacker-controlled in any cloned repo — and were joined to the repo root verbatim, so a `../`-laden or absolute path made sync `stat` and `wc -l` arbitrary files (existence/line-count oracle) and false-tombstone the entry, with no user action needed (SessionStart auto-runs sync). Absolute paths and paths with `..` components now skip the tombstone probes entirely and the entry is left untouched.

## [1.5.7] - 2026-07-09

### Fixed
- `install-statusline --target foo.sh` now migrates bash custom targets carrying a v1.5.0–v1.5.5 `--cwd`-less marker block (strip + re-splice) instead of no-op'ing on the existing markers — closes the v1.5.6 Known gap. `fi_strip_target_markers` gained a bash case (same `#` markers and `# found-issues:seg` trailer as python; splice form is the constant `${__FI_SEG}`), and the bash handler now runs `fi_target_is_v15x_broken` like the node/python handlers. No v1.4.x branch for bash — that shim was always POSIX-correct.
- Custom-target migration no longer mutates the target before backup/dry-run handling. Previously the node/python handlers stripped the old marker block from the target file *in place* before the mode check, so (1) a default dry-run on a v1.4.x/v1.5.x target silently destroyed the existing integration with no backup, and (2) in apply mode the timestamped backup captured the already-stripped file, not the user's original — and a re-splice failure after the strip left the target with no integration and no true backup. The strip now operates on a scratch copy (`fi_strip_to_scratch`); the target is untouched until the apply-mode atomic rename, and dry-run diffs original → migrated as one change.
- Custom-target splice awk (all three handlers): a splice point on line 1 of a file with no shebang/preamble got the segment splice but never the marker block that defines it — the `(NR in splice_set)` rule fired before the block-at-top rule, so a one-line statusline referenced an undefined `__FI_SEG`/`__fiSeg`/`_fi_seg` and every re-run appended another splice instead of no-op'ing. The block-at-top rule now falls through to the splice handling.
- `fi_strip_target_markers` only touches installer-emitted splice lines (tagged with the `found-issues:seg` trailer) — previously the v1.5.x literal strips ran on every non-block line, silently deleting user-authored segment references (extra placements, emitted snippets) during migration. All three languages also strip hand-edited splice variants the exact-literal match misses (bash: unbraced `$__FI_SEG`, `${__FI_SEG:-}`; node: `${__fiSeg(<any args>)}`; python: `{_fi_seg(<any args>)}`) — a leftover python variant was worst: the re-splice inserts at the first `")` on the line, corrupting a hand-edited splice into a SyntaxError (found by the v1.5.7 verify pass).
- Node/python apply paths now guard the final atomic rename like the bash handler does — an unwritable target directory previously aborted via `set -e` with no message, leaking three temp files next to the user's statusline.

### Changed
- Bash custom targets that contain a v1.5.x marker block but no recognizable splice point (AI-fallback installs with non-standard output patterns) now exit 11 with a "file is unchanged, use the AI fallback" message instead of the previous silent exit-0 no-op. The no-op left the broken `--cwd`-less block rendering an empty segment forever; the error is actionable and the file is never modified.

### Internal
- Test suite de-time-bombed: 12 tests (5 segment-contract byte-snapshots, the solo-residual label test, the autosync label test, and 5 custom-target runtime e2e tests) hardcoded fixture entry dates that crossed the 30-day stale threshold around 2026-06-12 — the stale counter appeared, the residual label flipped from "N issue(s)" to "N other", and the whole suite went silently red on main for almost a month (no bats CI ran between PRs). Date-sensitive fixtures now use `$(date +%Y-%m-%d)`. Deliberately-old dates in stale-specific tests are untouched.
- CI: weekly scheduled run (Mondays 06:00 UTC) + `workflow_dispatch` on the test workflow, so time-dependent breakage on an idle main surfaces within a week instead of ambushing the next PR. Scheduled/manual runs bypass the paths-filter and always run the full matrix. The concurrency group includes `github.event_name` so the canary and push-to-main runs can't cancel each other; GitHub's 60-day-inactivity auto-disable of schedules is documented next to the cron.
- 11 new regression tests: bash v1.5.x migration (happy path, shebang-less line-1 splice for fresh install + migration, unbraced `$__FI_SEG`, user-authored `${__FI_SEG}` preservation, dry-run-untouched, backup-is-original) and dry-run-untouched pins for the node/python v1.4.x AND v1.5.x migration branches.

## [1.5.6] - 2026-06-09

### Fixed
- Statusline segment templates now pass an explicit `--cwd` to `status --format=segment`. The blocks `cd` into the workspace dir, but `cmd_status`'s search-root priority is `--cwd` > `$CLAUDE_PROJECT_DIR` > `$PWD` — so a `CLAUDE_PROJECT_DIR` inherited from the statusline subprocess (= where the *session* started, often `$HOME`) silently overrode the `cd`, scoped the file walk to the wrong root, and rendered an empty segment for any session launched outside a project dir even while working inside one. Real-world hit 2026-06-09: a session launched from `$HOME` working in `agent-config` (2 open entries) showed no counter; the debug log proved `CLAUDE_PROJECT_DIR=$HOME` reached the subprocess while `workspace.current_dir` pointed at the repo. Applies to all four templates: canonical inline (LINE1 splice), canonical append, Node, and Python. The `cd` is kept deliberately — the segment-autosync background `$0 sync` inherits `$PWD`, not `--cwd`.
- Custom-target bash template (`fi_generate_bash_marker_block`) now resolves the workspace from `$input` JSON `workspace.current_dir` FIRST and falls back to `$CLAUDE_PROJECT_DIR` — the previous env-first order pinned the segment to the session's start dir instead of tracking the live workspace.
- Existing installs migrate automatically: `fi_statusline_state` now requires `--cwd` in the marker block for `installed-fixed`, so v1.0.2–v1.5.5 cd-only blocks classify as `installed-broken` and `install-statusline` (re-run by SessionStart self-heal / agent-sync post-hooks) rewrites them in place. Node/Python custom targets get the same treatment via the new `fi_target_is_v15x_broken` detector wired into both target handlers and the posix state branch.

### Known gaps
- Bash *custom-target* installs (`--target foo.sh`) with a v1.5.x block are still a no-op on re-run — `fi_strip_target_markers` has no bash strip support, so there is no safe rewrite path. Tracked in `docs/found-issues.md`; canonical `~/.claude/statusline.sh` installs are unaffected (they migrate via the uninstall/reinstall path above).

### Internal
- `fi_target_is_v15x_broken <path> <language>` — marker block present, invokes `status --format=segment`, lacks `--cwd`. Supports node/python/bash detection (bash used by the canonical state machine only, per the gap above).

## [1.5.5] - 2026-05-22

### Fixed
- `stop-reminder` hook now silently skips when `CLAUDE_CODE_ENTRYPOINT` is set to anything other than `cli` — the marker-discipline requirement only makes sense for interactive Claude Code sessions where a human operator reads each response and acks via `<!-- found-issues-checked: ... -->`. Headless `claude -p` invocations (`CLAUDE_CODE_ENTRYPOINT=sdk-cli`), direct SDK use, and orchestrator-dispatched sessions have no addressee for the discipline — the dispatched model receives the "Stop blocked" stderr without context, can't satisfy a requirement it doesn't know about, and burns turns trying to fix the wrong thing. `stop_hook_active` only breaks immediate same-turn retry loops; multi-turn confusion spirals slipped past it. Real-world incident 2026-05-22: an Orchard `proposals build` dispatch stalled 23 min with 0/23 tasks complete because the dispatched Claude couldn't satisfy the marker convention. The fix is conservative — only an explicit non-`cli` value triggers the skip, so empty/missing entrypoint (test invocations, manual hook runs) keeps the original enforcement.

### Internal
- 4 new regression tests in `tests/stop-reminder.bats` cover (1) skip on `sdk-cli`, (2) enforce on `cli`, (3) enforce when unset (backward compat for tests and direct runs), (4) skip on any other non-`cli` value (future-proofs against new SDK entrypoints).

## [1.5.4] - 2026-05-21

### Fixed
- `format-enforcer` hook now blocks `[fixed]` entries that lack a verification token. The hook validated format (em-dash, lowercase status, canonical PR/commit annotation shape) but did not validate workflow — so a direct `Edit` flipping `[open]` → `[fixed]` passed silently because the resulting line was well-formed. Bypassed `skills/rules/SKILL.md` hard rule #3 ("Never mark `[fixed]` without verification"). Real-world hit on 2026-05-21: an unrelated Claude Code session flipped an entry via raw `Edit` with no `(PR:…)` / `(commit:…)` / `(verified:…)` annotation, fix uncommitted-to-remote and unverified. The hook now rejects any `[fixed]` line missing at least one of `(PR: org/repo#N)`, `(commit: <sha>)`, `(verified: ai|review)`, or `(closure: tombstone)`. Demoted forms (`(PR-closed: …)`, `(commit-stale: …)`) do NOT count — they are weak evidence per the sync spec, not verification.

### Internal
- 11 new regression tests in `tests/format-enforcer.bats` cover the verification-token check (block-without-token, block-on-Edit-transition, allow each canonical token, block demoted-only forms, mode-tier silencing).
- One existing test in `tests/format-enforcer-new-annotations.bats` updated: the `(PR-closed: ...)` "happy path" example now pairs the demoted annotation with `(verified: ai)` to reflect the canonical post-sync shape.

## [1.5.3] - 2026-05-20

### Fixed
- `pre-branch-delete` hook now short-circuits when the default branch does not track the issues file at all (tested via `git cat-file -e`). The guard's "promote entries to the default branch before deleting" contract is incoherent in that regime — there is no canonical file on main to promote into. Surfaces when a repo transitions `docs/found-issues.md` from tracked to per-developer-local (gitignored): old feature branches still carry the tracked file, and prior to this fix the hook compared the branch-tracked content to an empty main keyset and false-positive-blocked every `git branch -d / -D` against those branches. Hook now emits a one-line "promote-guard skipped" note on stderr and exits 0.
- `pre-branch-delete` hook now parses a leading `FOUND_ISSUES_PROMOTE_GUARD=off ` prefix from the command string itself. `docs/configuration.md` advertised this prefix as a one-shot bypass, but inside Claude Code the hook subprocess never inherits per-command env from the command string — the prefix only takes effect when bash runs the inner git command. The documented escape hatch now works as advertised in the Claude Code Bash-tool context.

### Internal
- Two new regression tests in `tests/pre-branch-delete.bats` cover both fixes.

## [1.5.2] - 2026-05-15

### Fixed
- `fi_parse_entry` now extracts the path from entry-location forms that include a symbol name and/or approximate line range after the path token — e.g. `bin/found-issues fi_strip_target_markers ~1982-1989 — …`. Pre-fix, the location regex required the path token to stand alone before ` — `, silently breaking `annotate-pr` / `annotate-commit` matching for affected entries (they never got auto-flipped to `[fixed]` on PR merge). Discovered 2026-05-15 while annotating PR #92 against five 2026-05-13 entries; all five required manual `sed` annotation. Fix takes the first whitespace-delimited token as the path candidate. Regression coverage added in `tests/parse-entries.bats`.

## [1.5.1] - 2026-05-15

### Fixed
- `cmd_doctor` runtime probe now JSON-escapes the synthetic-stdin `current_dir` value. Paths containing `"` or `\` no longer produce malformed stdin and false-FAIL a working integration.
- `cmd_doctor` runtime-error detection now scans **stderr only** (previously combined stderr+stdout). Legitimate statusline stdout containing keywords like `undefined` (detached HEAD with `branch=undefined`) or path tokens like `cannot-wait` no longer trigger a false FAIL.
- Node + Python statusline shims pass cwd and CLI path to `bash -c` as positional argv (`$1`, `$2`) on Windows instead of interpolating them into the command string. Paths containing `"` or `'` can no longer break the invocation. The locked `--format=segment` output bytes are unchanged.

### Internal
- `fi_strip_target_markers` no longer carries dead-code `sub()` patterns (`${__fiSeg(...)}` / `{_fi_seg(...)}` with greedy `[^)]*`) that could never match the v1.5.x splice forms. Migration path is unchanged; cleanup only.
- Added `KEEP IN SYNC` comments above the duplicated v1.4.x discriminator `awk` programs in `bin/found-issues` (`fi_target_is_v14x_broken`) and `hooks/session-start.sh`. The hook cannot source the binary without re-triggering SessionStart, so the duplication is structural — comments flag the drift risk for future maintainers.

## [1.5.0] - 2026-05-13

### Added
- `doctor` runtime probe pipeline: pipes synthetic Claude Code stdin into the real statusline, captures stdout, asserts the segment string is present. Reports OK / INCONCLUSIVE (during conflict) / FAIL with sub-probes narrowing the cause.
- `doctor-statusline-runtime` subcommand: standalone runtime probe for iterative debugging (AI agents and humans).
- Doctor now reads `~/.claude/settings.json` for custom statusline targets (`statusLine.command`) and extends static state detection to Node + Python marker formats.
- `fi_has_conflict_markers` parser helper exposing merge-conflict source-file state.
- `FOUND_ISSUES_REMINDER_VERBOSITY` env var (`full`/`terse`/`auto`) controls stop-hook message verbosity. Default `auto` shrinks the 8-line educational message to a single line once `~/.claude/found-issues/.onboarded` exists.
- SessionStart auto-migration for v1.4.x marker blocks: existing custom Node/Python statusline integrations are rewritten in place on next session start, with timestamped backup. Opt-out: `FOUND_ISSUES_AUTO_MIGRATE=off`. Symlinks are skipped.

### Fixed
- **Bug 1** (Windows breakage): The generated Node and Python shim blocks no longer use POSIX-only commands (`command -v`, `ls | sort -V | tail -1`, `process.env.HOME` / `os.environ['HOME']`). They now use `os.homedir()` / `pathlib.Path.home()`, enumerate the plugin cache via filesystem APIs, and invoke `bin/found-issues` via `bash -c` on Windows (Git Bash mediation).
- **Bug 2** (cwd-from-stdin): The shim's segment invocation is now deferred via a function (`__fiSeg(dir)` in Node, `_fi_seg(_dir)` in Python). The splice form opportunistically captures the host statusline's in-scope workspace variable (`dir` or `cwd`) before falling through to env vars. Statuslines that parse stdin (claude-hud, GSD, dotfiles-managed scripts) now get accurate counts.
- **Bug 3** (multi-branch splice): `fi_find_<lang>_splice_point` now returns all line numbers matching the highest-priority pattern. Every output branch in a conditional statusline gets the segment, not just the first.
- **Bug 4** (parser conflict-blind): `fi_entries` skips lines inside `<<<<<<< / >>>>>>>` merge-conflict regions. Statusline counts no longer inflate during a merge.

### Changed
- Marker-block internal contract: `__fiSeg` is now a function, not a value (Node). `_fi_seg` is callable with optional `_dir` (Python). Bash unchanged. Existing v1.4.0/v1.4.1 installs are auto-detected on the next `install-statusline --target`, `doctor`, or session start and offered/applied a migration with timestamped backup.
- Splice form: `${__fiSeg}` → `${__fiSeg(typeof dir!=='undefined'?dir:(typeof cwd!=='undefined'?cwd:undefined))}`. The locked `--format=segment` output bytes are **not** changed; only the internal injection point.

### Internal
- New end-to-end CI test group runs the generated shim against synthetic Claude Code stdin on Linux, macOS, and Windows. Previously CI only verified syntax (`node --check`), which let the v1.4.x Windows regression through.
- Multi-branch statusline fixtures added for all three target languages.
- ~620 new lines of code + tests across `bin/found-issues`, `lib/parse-entries.sh`, `tests/cli-doctor.bats`, `tests/cli-install-statusline-custom-target.bats`, `tests/cli-status.bats`, `tests/session-start.bats`, `tests/stop-reminder.bats`, `tests/helpers.bash`.

## [1.4.1] - 2026-05-12

### Fixed

- **`hooks/stop-reminder.sh` + `hooks/session-start.sh` — `awk: towc: multibyte conversion failure`.** All 3 `awk` invocations in the hooks/ tree now run under `LC_ALL=C` so GNU awk treats input as opaque bytes rather than calling libc's `mbrtowc()` per byte. Without this, AI-response transcripts containing em-dashes, check marks, smart quotes, or any non-ASCII UTF-8 could trip awk's multibyte state machine on certain byte boundaries — the Stop hook then surfaced the raw `towc: multibyte conversion failure` error to the model and `last_turn` extraction was empty/garbled, breaking the marker-presence check silently across many sessions. Patterns matched in these awk scripts are all ASCII, so byte-mode is semantically correct (no character-class behavior is lost). Regression test in `tests/stop-reminder.bats` forces `LC_ALL=en_US.UTF-8` and asserts no `towc` error appears in hook output.

### Internal

- `bin/found-issues` awk calls in install/uninstall flows were NOT touched in this release. They operate on internally-controlled data shapes (statusline marker blocks, user splice scripts) and have not been reported as failing. If a user surfaces a multibyte failure in those code paths, follow up with the same `LC_ALL=C` prefix per-call.

## [1.4.0] - 2026-05-12

### Added

- **Custom-statusline auto-integration.** `/found-issues:setup` now offers to splice the counter into user statuslines at non-canonical paths (`statusLine.command` in `settings.json` pointing somewhere other than `~/.claude/statusline.sh`). Supports bash/sh, Node, Python — language detected from extension + shebang. Behind a new CLI flag: `found-issues install-statusline --target <path> --language=<auto|bash|node|python> [--dry-run|--apply]`. Mirrors all canonical-install safety guarantees: timestamped backup, atomic write, idempotent re-install, pure-CLI reversible uninstall via `uninstall-statusline --target <path>`.
- **Public contract for the segment surface.** New [`docs/statusline-integration-contract.md`](docs/statusline-integration-contract.md) documents the frozen public-surface behavior of `found-issues status --format=segment`. Snapshot-tested in `tests/contract-segment.bats` (12 tests). User statusline integrations depend on this contract holding across versions; the document specifies the only-allowed evolution path (additive `--format=segment-v2`).
- **AI-mediated fallback paths** in `/found-issues:setup` for the three edge cases where deterministic splice can't proceed: splice point not found (exit 11), multiple existing splices (exit 16), markers stripped from a prior install (exit 17). `Edit` is now in setup.md's allowed-tools — scope-limited to these fallback paths.

### Internal

- New CLI subcommand functions in `bin/found-issues`: `fi_detect_target_language`, `fi_find_bash_splice_point`, `fi_find_node_splice_point`, `fi_find_python_splice_point`, `fi_generate_bash_marker_block`, `fi_generate_node_marker_block`, `fi_generate_python_marker_block`, `cmd_install_statusline_custom_target` (+ per-language handlers), `cmd_uninstall_statusline_custom_target`.
- New test files: `tests/cli-install-statusline-custom-target.bats` (27 tests), `tests/setup-custom-statusline-flow.bats` (6 tests).
- macOS awk compatibility workaround: marker blocks are written to a temp file and read via `getline` inside the per-language awk scripts (the simpler `-v block="$(...)"` form fails on BSD awk with multi-line values). Template-literal and f-string injections use manual `substr`/`index` splicing instead of `sub` with `\1` backreferences (also unsupported on BSD awk).
- `.gitignore` adds `tmp/` to protect against ad-hoc test debugging that bypasses bats's `fi_setup_tmp` isolation.

## [1.3.0] — 2026-05-12

### Added — mid-session statusline freshness

Pre-1.3, the `in PR` counter in the statusline only flipped when sync ran — and sync only ran at SessionStart. Users monitoring their own PRs from a long-running Claude Code session would merge a PR, see the count stay stuck, and assume something was broken. The workaround was to start a new session, which is heavy. v1.3.0 closes the loop with two complementary auto-refresh paths.

- **`hooks/post-pr-state.sh`** — new PostToolUse Bash hook. Fires when Claude (or the user via `!`) runs `gh pr merge`, `gh pr close`, or `gh pr reopen`. The hook spawns `found-issues sync` in a detached subshell; the user's session is never blocked on the gh network calls. Next statusline render — typically within a second of the merge command exiting — shows the new count. Catches the high-frequency case of self-initiated PR state changes inside the session.

- **Segment auto-sync in `found-issues status --format=segment`.** The statusline command itself opportunistically refreshes the on-disk file in the background. Throttled by `~/.cache/found-issues/segment-autosync-ts` (default 10 min — tunable via `FOUND_ISSUES_SEGMENT_AUTOSYNC_INTERVAL`). Catches external state changes that the PostToolUse hook can't see — teammate merges your PR on GitHub web, you merge from another terminal, etc. The timestamp is touched *before* the background sync spawns so concurrent renders in parallel sessions don't double-spawn.

Both paths are fire-and-forget — zero AI latency, no foreground network I/O during a turn. Together they give "feels live" statusline behavior without the cost of an actual long-running daemon or per-turn sync.

### Added — env-var tunables

- `FOUND_ISSUES_POST_PR_STATE=off` — disable the PostToolUse hook entirely
- `FOUND_ISSUES_SEGMENT_AUTOSYNC=off` — disable segment auto-sync entirely
- `FOUND_ISSUES_SEGMENT_AUTOSYNC_INTERVAL=<seconds>` — override the throttle window (default 600)
- `FOUND_ISSUES_AUTOSYNC_CMD` — internal/testing knob: overrides the dispatched sync command. Lets bats tests substitute a marker-writer without invoking real `gh pr view` calls.
- `FOUND_ISSUES_CACHE_DIR` — internal: override the cache root for the autosync timestamp (used by tests for isolation; in production defaults to `~/.cache/found-issues`).

All documented in [`docs/configuration.md`](docs/configuration.md).

### Tests

`tests/post-pr-state.bats` (10 cases): match/no-match logic for `gh pr merge|close|reopen`, command-chain matching (`&& gh pr merge`), false-positive avoidance (`mergeable` substring), opt-out behavior, non-Bash tool ignore.

`tests/cli-status-autosync.bats` (7 cases): trigger on first render, skip within throttle, re-trigger after interval, opt-out, format gating (segment only, not plain/json), output preservation, no-op when issues file is missing.

Full suite: **360/360** passing.

### Reference

- PR: [#86](https://github.com/AltDoug/found-issues/pull/86)
- Background: triggered by the v1.2.1/v1.2.2 release dogfood — counter stayed at "2 in PR" through both PR merges until the operator manually ran `/found-issues:sync`. Confirmed the design hole and motivated this release.

## [1.2.2] — 2026-05-12

### Fixed — annotate-pr / annotate-commit silent path mismatch

`fi_parse_entry` in `lib/parse-entries.sh` used a greedy `sed -E 's/^.*[0-9]{4}-[0-9]{2}-[0-9]{2} //'` to skip past an entry's leading date and isolate the location field. When the symptom text contained *additional* ISO dates — very common in forensic timelines like "regressed on 2026-04-30" / "surfaced 2026-05-10" — `.*` ate past the entry-date and stripped into the symptom. The parsed `path=` field came back empty.

Anything downstream that matched on `path=` silently failed. Most visibly: `found-issues annotate-pr <N>` and `found-issues annotate-commit <sha>` reported `"no [open] entries match"` even when the PR / commit clearly touched the entry's file. Discovered while annotating #83 against the stop-hook entry, whose symptom contained two dates — had to fall back to manual annotation.

Fix anchors the strip to the actual entry-prefix pattern instead of `.*`:

```diff
-sed -E 's/^.*[0-9]{4}-[0-9]{2}-[0-9]{2} //'
+sed -E 's/^- \[(open|deferred|fixed)\]( \[!\])? [0-9]{4}-[0-9]{2}-[0-9]{2} //'
```

Only the leading entry-date can match — extra dates in the symptom are preserved verbatim. Two new bats regressions in `tests/parse-entries.bats` cover the path-only and `path:line` shapes against a multi-date symptom.

### Reference

- PR: [#84](https://github.com/AltDoug/found-issues/pull/84)
- Surfaced by: trying to run `/found-issues:annotate-pr 83` against the stop-hook entry while shipping v1.2.1.

## [1.2.1] — 2026-05-12

### Fixed — Stop hook actually enforces the marker again

The plugin's central discipline-enforcer — the Stop hook that nudges Claude to acknowledge `docs/found-issues.md` at the end of every code-modifying turn — has been a silent no-op since the v0.1.2 smart-fire patch (2026-05-08). Two compounding bugs were masking each other.

- **Smart-fire awk treated tool_result envelopes as user-message boundaries.** Real Claude Code transcripts wrap tool_result content in a top-level `"type":"user"` envelope (role:`user`, content:tool_result). The awk in `hooks/stop-reminder.sh` used `/"type":"user"/` to find the most-recent user boundary, so every tool_result reset the buffer and discarded the earlier assistant tool_use. On a normal tool-use turn (assistant tool_use → tool_result envelope → assistant final text), `last_turn` ended up containing only the closing text — no `"name":"Bash|Edit|…"` match — and smart-fire exited 0 silently. The hook fired but never reached the marker check. Fixed by adding `&& !/"tool_use_id"/` to the awk pattern; tool_result envelopes always carry `tool_use_id` on the same line, real user messages never do.

- **Marker check raced the transcript flush.** Once smart-fire was patched, the hook started blocking turns where the assistant *had* included the marker. Forensics: slicing the transcript to its byte length at the moment Stop fired (immediately after the assistant message was created) and replaying the hook against the slice returned `exit=0` correctly. The live run had returned `exit=2`. Claude Code streams tool results to the transcript as tools run but buffers the closing assistant text until end-of-turn flush; Stop fires in between, so the marker check reads stale content. Fixed by (a) honoring `stop_hook_active` to break the re-prompt loop on retry-fires (matches the convention from `~/.claude/hooks/stop-tests-pass.sh`), and (b) one 300ms retry on the marker grep to absorb the flush race.

### Tests

Four new bats cases in `tests/stop-reminder.bats` cover the realistic transcript shape (tool_result envelope present), the marker-present variant, and both `stop_hook_active` arms. Existing smart-fire and FOUND_ISSUES_STOP_REMINDER tests intact. Full suite: 341/341.

### Reference

- PR: [#83](https://github.com/AltDoug/found-issues/pull/83)
- Regression introduced by: [#18](https://github.com/AltDoug/found-issues/pull/18) (v0.1.2 smart-fire patch)
- Why it survived testing: pre-existing bats fixtures used simplified JSON without the `tool_use_id`-bearing envelope shape that real transcripts emit.

## [1.2.0] — 2026-05-11

### Added — sync self-healing

- **Auto-demote closed-without-merge PR annotations.** `(PR: org/repo#N)` on a CLOSED PR is rewritten to `(PR-closed: org/repo#N)`. Entry becomes eligible for AI verification in `/found-issues:sync` Phase 2, and stops inflating the statusline's `in PR` counter.
- **Auto-demote unresolvable commit annotations.** `(commit: <sha>)` whose SHA no longer resolves on the default branch (squash-merged, force-pushed) is rewritten to `(commit-stale: <sha>)`. Same eligibility + counter treatment as PR-closed.
- **Auto-correct file renames before tombstone closure.** When a missing file is detected, sync now checks `git log --diff-filter=R` for a rename target. If found, the entry's path is updated in-place and a `(renamed-from: ...)` annotation preserves the original path. Replaces the silent false-positive `[fixed]` flip.
- **gh-based default-branch fallback.** When `origin/HEAD` symref is unset, sync falls back to `gh repo view --json defaultBranchRef` (1h session cache) before the last-resort literal `main`. Fixes silent PR-merge misdetection on `master`/`trunk`/`develop` repos.
- **`doctor` extensions.** Now reports `gh auth status` and `origin/HEAD` symref status with remediation hints.
- **Loud warning on gh-empty.** When `gh pr view` returns empty for an annotated PR (typo, deleted, network), sync now emits an aggregated warning at the end of the run instead of silently skipping.

### Changed

- **Counter semantics.** `in PR` now counts only active `(PR: ...)` — demoted forms are excluded. `stale` now absorbs `(PR-closed: ...)` and `(commit-stale: ...)` regardless of date. Existing date-based stale logic unchanged.

### Internal

- Sync's per-PR gh calls consolidated: one `gh pr view` per PR returning `state`, `baseRefName`, `mergedAt`, `isDraft` in one shot.
- New gh-mock PATH shim (`tests/bin-shims/gh`) gives bats tests deterministic coverage of PR-state branches that were previously untested.

### Migration notes

No user action required. All annotation lifecycle work runs passively in `/found-issues:sync` (which fires on SessionStart). Existing `docs/found-issues.md` files are forward- and backward-compatible.

### Known limitations

- **Rename substitution scope.** When sync auto-corrects a renamed file's path, it uses string substitution on the entry line. If the entry's symptom text happens to contain the literal old path as a substring, that occurrence will also be rewritten. Rare in practice (symptom text is free-form English; paths are usually only in the location prefix), but worth flagging. If it bites, edit the entry by hand to restore the symptom text.

### Reference

- Gap analysis: [`docs/superpowers/audits/2026-05-11-annotation-lifecycle-gaps.md`](docs/superpowers/audits/2026-05-11-annotation-lifecycle-gaps.md)
- Design spec: [`docs/superpowers/specs/2026-05-11-sync-self-healing-design.md`](docs/superpowers/specs/2026-05-11-sync-self-healing-design.md)
- Implementation plan: [`docs/superpowers/plans/2026-05-11-sync-self-healing.md`](docs/superpowers/plans/2026-05-11-sync-self-healing.md)

## [Unreleased]

## [3.16.0] - 2026-12-20

### Added
- Auto-fix can use Gemini through Antigravity CLI (`agy`) for classification, editing and read-only verification. Each role records usage against optional token caps. T3's Antigravity bridge gets plain skill names and launches the session's own engine.
- Re-run `found-issues install-codex-hooks` and review the new entries in `/hooks` to enable Codex T3 PR annotations, sync after confirmed merges and one quiet reminder after edits. The Antigravity bridge also supports the reminder.
- Set `autofix.sweepTestCommand` for focused checks after each sweep entry. The full baseline and final checks remain mandatory.

### Fixed
- Handle plain-text Codex shell results and apply an explicit engine choice to the classifier at claim time. A malformed classification response no longer counts as a completed review.
- Respect pinned providers in Claude auto mode and mixed queues. A classifier attempt counts against the daily sweep limit even when it returns no usable tags.
- Dedicated auto-fix children skip the interactive rules and backlog on session start. File-open hooks use fewer subprocesses.
- Isolate the test harness from inherited Codex and Antigravity settings so a hook-launched baseline can test every provider.

## [3.13.2] - 2026-12-12

The Codex Stop hook no longer blocks unless block mode is on.

### Planned

- Demo GIF embedded in README
- Submission to official Claude Code marketplace

## [1.1.0] — 2026-05-11

### SemVer recalibration

This release is **v1.1.0 instead of v1.0.7** as a SemVer correction. Two of the four fast-follow items below add new functionality (`defer --mute-until` flag and the new `doctor` subcommand) — under strict [SemVer 2.0.0](https://semver.org/spec/v2.0.0.html) that's a MINOR bump (`1.0.x → 1.1.0`), not PATCH (`1.0.6 → 1.0.7`).

Historical note: v1.0.5 should have been v1.1.0 too — it added new subcommands (`defer`, `promote-deferred`), a new lifecycle state (`[deferred]`), and new flags. The mis-numbering was caught in v1.0.7 planning but the v1.0.5 tag is permanent. Going forward, **the new `scripts/check-version.sh` CI guard** (added in this release) blocks any PR that adds an `### Added` section under a PATCH-only bump.

See [`docs/versioning.md`](docs/versioning.md) for the rules + decision tree.

### Audit-driven fast-follows (4 PRs, all from the 2026-05-10 UX audit's "worth a v1.0.6 if time permits" list)

v1.0.6 shipped the P0 + 3 P1s. v1.1.0 picks up the four "fast-follow" items that the audit flagged as worth shipping but not blocking. Same audit doc, same priority ladder — these were P2-ish polish that the audit explicitly recommended as next-up.

### Added (surfaces 8.2 / 8.6 / 9.2 + cross-cutting #3)

- **`docs/configuration.md`** (PR #64) — canonical env-var reference. Lists every plugin-readable env var (5 hook opt-outs, 3 defer-flow tunables, stale-days, mode override, 4 internal/testing knobs) with defaults, scope, and concrete examples. README's Docs section links to it. Closes the audit's cross-cutting observation #3 ("env-var opt-outs exist but are scattered").

### Added (surface 4.4)

- **`defer --mute-until YYYY-MM-DD`** (PR #66) — new flag on `found-issues defer` that suppresses the recurrence nudge until a target date. Useful when an entry is genuinely blocked for a known period (legal review, third-party fix, post-launch window). Touches still record during the mute (history preservation); only the nudge / auto-promote logic is short-circuited. Critical `[!]` entries are muted too — if the user explicitly muted a critical entry, that's their call. `promote-deferred` strips the annotation on flip to `[open]` since it's a defer-state concept. Strict ISO format; past dates warn but defer succeeds.
- 2 new lib helpers in `lib/parse-entries.sh`: `fi_extract_mute_until`, `fi_is_muted` (lexical ISO comparison — no `date` arithmetic).

### Changed (surface 4.2)

- **Defer overshoot wording** (PR #65) — `fi_handle_deferred_touch` now distinguishes at-threshold from past-threshold cases. Pre-v1.0.7 the wording was identical; users couldn't see at a glance how far past threshold an entry had drifted.
  - At threshold (count == M): `(now Nx, threshold M)` / stdout `(at threshold)` — unchanged.
  - Past threshold (count > M): `(now Nx, K past threshold of M)` / stdout `(past threshold by K)` — new.
  - Below threshold: unchanged.
  - Audit's claim that "nudge doesn't fire on overshoot" was incorrect (the existing `>=` check already fired); this PR is the remaining wording-precision improvement.

### Added (surfaces 5.2 + 6.2)

- **`found-issues doctor`** (PR #67) — general-purpose health diagnostic. Aggregates 7 sections into one screen of output:
  1. Plugin runtime (CLI path, lib dir, onboarding marker)
  2. Statusline state (delegates to `fi_statusline_state` — same 5-state classifier as `doctor-statusline`)
  3. gh CLI auth state
  4. Mode detection + cache state + `FOUND_ISSUES_MODE` override surfacing
  5. Hook opt-outs (which of the 5 env vars are `=off`)
  6. Tunables (non-default) — only shown when any of `FOUND_ISSUES_DEFER_TOUCH_THRESHOLD` / `FOUND_ISSUES_DEFER_ESCALATION_FACTOR` / `FOUND_ISSUES_STALE_DAYS` is set
  7. Issues file (path, per-status counts, suspicious-entry flags — `[open]` with stray `(fixed: ...)`, `[fixed]` without closure-date annotation)
- Ends with a "Recommended next" list of concrete fix commands.
- Read-only; always exits 0. Locale-aware glyph fallback (UTF-8 → ✓/!/✗, ASCII → OK/!!/FAIL).
- Wrapped as `/found-issues:doctor`. README slash-commands table updated.

### Added (versioning discipline)

- **`docs/versioning.md`** — canonical SemVer rules with concrete examples drawn from this project's release history. Decision tree for "is this PATCH or MINOR or MAJOR?"
- **`scripts/check-version.sh`** — CI guard that enforces two invariants:
  1. `FI_VERSION` in `bin/found-issues` matches the top-most `[X.Y.Z]` section header in `CHANGELOG.md`.
  2. If the latest version's bump from the previous is PATCH-only (X.Y unchanged, Z incremented), the latest section must NOT contain `### Added` — additive changes require a MINOR bump.
- Wired into `.github/workflows/test.yml` as a new lint step (runs alongside `shellcheck` / `json validation` / `test name ASCII guard`). Bats tests at `tests/check-version.bats` cover the positive + negative paths.

### Tests

- 261 → 297 (+36 across PRs #65/#66/#67 fast-follows + version-check infra).

## [1.0.6] — 2026-05-11

### Audit-driven fixes (5 PRs, all from the 2026-05-10 UX audit)

The 2026-05-10 end-to-end UX audit ([`docs/superpowers/audits/2026-05-10-ux-audit.md`](docs/superpowers/audits/2026-05-10-ux-audit.md)) walked the 10 surfaces a new user touches in their first 30 minutes and surfaced one P0 + three P1s + a triage of P2/nice-to-have items. v1.0.6 ships the P0 and all three P1s; the P2/nice-to-have items are batched for v1.1+.

### Fixed (P0 — surface 8.1)

- **`hooks/pre-branch-delete.sh` matches by dedup key, not full-line equality** (PR #59). The hook was comparing branch `[open]` entries to main's content via `grep -Fxq`. After a feature branch's entry was annotated with `(PR: ...)` and merged, main's sync flipped it to `[fixed]` and appended `(fixed: YYYY-MM-DD)` — the branch's verbatim `[open]` line no longer matched the new `[fixed]` line, so the hook **hard-blocked deletion of a fully-merged feature branch**. Now compares by dedup key (path:line:symptom) across all statuses on main; promoted entries are correctly recognized regardless of status flip or appended annotations. Hit during the 2026-05-10 `fix/install-statusline-cwd` cleanup. 3 new bats regression tests.

### Fixed (P1 — surfaces 1.1 + 6.1)

- **AGENTS.md install + uninstall sections synced with README** (PR #60). AGENTS.md (the AI-facing source of truth) had drifted from README (the human-facing source of truth) on both install (4-command flow with `/reload-plugins` vs. 2-command + restart) and — more critically — uninstall (claimed `/plugin uninstall` deletes plugin-private state; it does NOT, leaving `~/.claude/found-issues`, the statusline marker block, the mode cache, and the `/fi` alias as orphans). An AI assistant helping a user uninstall would have followed AGENTS.md and created exactly the orphan state PR #50 was meant to mitigate. New `tests/docs-consistency.bats` (6 cases) fails CI on future drift between the two documents.

### Fixed (P1 — surface 3.3)

- **`fi_handle_deferred_touch` emits stdout summary in addition to stderr** (PR #61). Pre-v1.0.6 the deferred-touch path printed only to stderr — wrappers (sidecar tools, CI smoke tests, non-Claude-Code adapters) that swallow stderr saw zero feedback for an action-required event (the nudge, threshold flag, auto-promote). Now emits a single parseable stdout summary line per call (three shapes: below threshold, at threshold "consider promote-deferred", auto-promoted), followed by `cmd_status plain` for symmetry with the open-match and new-entry log paths. Existing stderr output unchanged. 3 new bats cases asserting stdout-only.

### Fixed (P1 — surfaces 2.1 + 9.1)

- **Statusline residual bucket relabels to "other" in mixed counters** (PR #62). The label `2 critical · 5 issues · 1 in PR` was unintuitive: critical is excluded from the residual `issues` count (`issues = total_open - in_pr - critical`), but users naturally tried to add them. Now relabels the residual to `other` whenever critical / in PR / stale is also showing: `2 critical · 5 other · 1 in PR`. The solo plain case (only the residual on display) keeps the natural "1 issue" / "N issues" wording — no regression for the common first-time experience. JSON wire format intentionally unchanged (`"issues": N`) for backwards compat with any external tooling. 5 new bats cases.

### Audit deliverable

- [`docs/superpowers/audits/2026-05-10-ux-audit.md`](docs/superpowers/audits/2026-05-10-ux-audit.md) (PR #58) — 373-line audit walking 10 surfaces with walked-through experience / friction observed / prioritized fixes. Canonical reference for what's coming in v1.1+.

### Tests

- 244 → 261 (+17 across the 4 fix PRs).

## [1.0.5] — 2026-05-10

### Added (defer recurrence flow — full lifecycle for [deferred] status)

- **`found-issues defer <match> [--reason "..."]` subcommand**: flips [open] → [deferred] for an entry matching `<match>`. On re-defer (entry has prior touch history from a previous defer→promote cycle), automatically increments a `(defer-cycle: N)` annotation and appends `;` to the `(touched: ...)` annotation to mark the new cycle boundary. Optional `--reason` captures a short note explaining why the entry is being deferred. Exit codes: 0 success, 1 no match, 2 ambiguous match, 3 already deferred, 4 has active `(PR: ...)` annotation (deferring an in-PR entry would silently drop it from both `issues` and `in PR` counters; blocked with two-option recovery message).
- **`found-issues promote-deferred <match>` subcommand**: inverse of defer. Flips [deferred] → [open] preserving all annotations as evidence of recurrence. Accepts positional or `--match` argument. Exit codes: 0/1/2/3 mirror defer's no-match / ambiguous / wrong-status semantics.
- **Recurrence detection in `found-issues log`**: the dedup loop now scans both [open] AND [deferred] entries. On match against [open], existing "Skipped — already logged" behavior preserved. On match against [deferred], the matched entry's `(touched: ...)` annotation is appended with today's date instead of creating a fresh [open] entry. Threshold checks fire above the per-cycle limit (default `3 * 2^(N-1)`: cycle 1 = 3 touches, cycle 2 = 6, cycle 3 = 12, ...). Non-critical entries print a stderr nudge suggesting `promote-deferred`. Critical (`[!]`) entries auto-promote inline.
- **Two new skills**: `/found-issues:defer` and `/found-issues:promote-deferred` wrap the new subcommands with prose guidance on when to use each.
- **Two env vars**: `FOUND_ISSUES_DEFER_TOUCH_THRESHOLD` (base, default 3) and `FOUND_ISSUES_DEFER_ESCALATION_FACTOR` (factor, default 2) override the threshold formula. Invalid values warn to stderr and fall back to defaults.
- **7 new lib helpers** in `lib/parse-entries.sh`: `fi_extract_touched_segment`, `fi_current_cycle_touch_count`, `fi_extract_defer_cycle`, `fi_extract_reason`, `fi_compute_threshold`, `fi_append_touch`, `fi_increment_defer_cycle`. All atomic (temp+mv pattern) for file mutations.
- **Hook acceptance**: `format-enforcer` and `pre-commit` hook regexes already accept `(touched: ...)`, `(defer-cycle: N)`, `(reason: ...)` annotations (block-on-bad-pattern, not allowlist) — confirmed by regression tests.
- **~60 new bats tests** across 4 phases. Total goes from 184 → 244. Density mirrors `cli-statusline.bats`.

### Architecture notes

- `[deferred]` is now a first-class lifecycle state with explicit transitions (`defer`, `promote-deferred`) and a passive recurrence signal (touch counter via dedup extension).
- Touch annotations use a `;` separator within `(touched: ...)` to demarcate defer-cycle boundaries. Threshold counting is per-cycle (after the last `;`), not cumulative — persistent history serves as evidence for future maintainers, not as a count toward the next nudge.
- Loop prevention: each defer→promote→re-defer cycle bumps `(defer-cycle: N)`. Each cycle's threshold doubles (configurable factor). Self-regulating — operator can keep deferring an entry they genuinely don't want to address; the plugin shuts up faster each cycle.
- Statusline counter unchanged — promotion (auto for critical, manual for non-critical) is the visibility event that bumps the existing `issues` count.

### Spec

[`docs/superpowers/specs/2026-05-10-defer-recurrence-flow-design.md`](docs/superpowers/specs/2026-05-10-defer-recurrence-flow-design.md)

## [1.0.4] — 2026-05-10

### Fixed (legacy-snippet auto-migration is now the default — completes the v1.0.3 self-heal for AI-driven setup)

- **`install-statusline` auto-migrates legacy snippets without `--migrate`.** v1.0.3 added detection + migration for pre-v0.1.7 handwritten snippets but gated it behind an explicit `--migrate` flag for safety. In practice this caused the silent-breakage symptom v1.0.3 was meant to fix: the AI-driven `/found-issues:setup` flow runs the picker without first running `doctor-statusline` (it's a prose-level pre-step), so a user with a legacy snippet picks "statusline segment", the picker invokes bare `install-statusline`, and the CLI bails with `return 1`. Claude doesn't always surface the bail. User uninstalls + reinstalls + re-runs setup — same outcome every cycle, because the legacy lines never get touched.
- **The fix:**
  - `install-statusline` (no flags) now auto-migrates `legacy-handwritten` and `legacy-and-installed` states the same way it already auto-rewrote `installed-broken` blocks. Symmetric with `cmd_uninstall`, which has always auto-stripped legacy snippets without `--migrate`.
  - **Backup safety net**: before stripping legacy lines, the CLI saves a timestamped backup at `~/.claude/statusline.sh.fi-bak-<YYYYMMDD-HHMMSS>`. If the strip heuristic ever mismatches a custom variant, recovery is one `mv` away.
  - **Loud stderr notice**: the CLI now prints a multi-line explanation of what was removed and points at the backup path before the migration runs, so users see exactly what changed.
  - **Opt-out preserved**: pass `--no-migrate` to restore v1.0.3 strict behavior (refuse to touch legacy lines, print manual recovery command). `--migrate` / `--force` stay as backwards-compatible no-ops.
  - **Doctor + SessionStart updated**: both surfaces now recommend plain `found-issues install-statusline` (no flag) as the fix for legacy state, since it's the single canonical entry point.
  - **`commands/setup.md` updated**: the "doctor pass before the picker" prose is now informational rather than required-for-correctness. Picker invokes bare `install-statusline`; AI doesn't need to branch by state or remember to pass `--migrate`.
- **Why flip the default**: the v1.0.3 reasoning was that the strip heuristic could mismatch user-edited variants. In practice, the heuristic only matches the specific 3-line operative pattern (`# ... found-issues ...` comment + `FI_SEG=$(found-issues status --format=segment ...)` line + `$FI_SEG`-using LINE1 follow-up); custom variants that diverged from the template wouldn't match. The cost of false-positive strip is low (one `mv` from the backup); the cost of preserving the opt-in barrier is silent breakage every time AI-driven setup misses the doctor-pass — exactly the failure mode this release fixes.

### Added

- **`fi_save_statusline_backup` helper** — copies `~/.claude/statusline.sh` to a timestamped sibling before destructive edits. Single-shot per migration; doesn't accumulate across repeated installs because subsequent runs hit `installed-fixed` and no-op.
- **2 new bats tests** in `tests/cli-statusline.bats`: `--no-migrate refuses legacy-handwritten` and `--no-migrate refuses legacy-and-installed` assert the strict opt-out still works. The pre-existing default-path tests for both legacy states are renamed and tightened: they now also assert the timestamped backup file exists and contains the pre-migration content. **182 tests total** (was 180).

### How existing users pick up the fix

- **Pre-v0.1.7 handwritten installs** (the cohort blocked by v1.0.3): `found-issues install-statusline` — no flag, just works. A timestamped backup is saved automatically.
- **Auto-discovery**: SessionStart nudge (still once per day) now points at the same plain command.

## [1.0.3] — 2026-05-10

### Fixed (silent-broken-statusline self-heal — completes the v1.0.2 fix for ALL pre-existing users)

- **`install-statusline` is now self-healing.** v1.0.2 fixed the cwd bug for *new* installs but left two cohorts of real users with silently-broken statusline counters: (1) public users who installed via v1.0.0/1.0.1 — they have a marker-bracketed segment that lacks `cd "$__FI_DIR"` handling; (2) early-adopter / dogfood users from pre-v0.1.7 — they have a 3-line handwritten snippet (no markers) embedded in their `~/.claude/statusline.sh` per the old setup.md template. Both cohorts see no counter even though install reported success.
- **The fix:**
  - `install-statusline` now classifies the existing state of `~/.claude/statusline.sh` (`none` / `installed-fixed` / `installed-broken` / `legacy-handwritten` / `legacy-and-installed`).
  - **`installed-broken` (v1.0.0/1.0.1 marker block missing cwd handling)**: auto-rewrites in place — no flag needed, because the markers give us deterministic block boundaries. Users just re-run `found-issues install-statusline` and it self-heals.
  - **`legacy-handwritten` (pre-v0.1.7 handwritten snippet)**: requires explicit `--migrate` flag. The CLI surgically removes the 3-line handwritten block (signature: a comment line containing `found-issues`, the `FI_SEG=$(found-issues status --format=segment ...)` invocation, and the LINE1 assembly follow-up) and inserts the canonical marker-bracketed block. Migration is opt-in because the heuristic could mismatch user-edited variants.
  - **`legacy-and-installed`**: cleans up both with `--migrate`.
- **New subcommand `doctor-statusline`**: dry-run diagnosis of the current state. Reports which of the 5 states the user's statusline is in and the recommended fix command. No file modifications.
- **SessionStart hook self-heal nudge**: detects broken/legacy statusline state at session start. If found, emits a one-time-per-day directive to Claude pointing at `found-issues doctor-statusline` and the migration command. Cost of breakage (silent broken counter) is high; cost of a one-line nudge is low.
- **`status` subcommand now accepts `--cwd PATH`** and falls back to `$CLAUDE_PROJECT_DIR` when no flag is passed. Defensive correctness for any caller that knows the workspace dir explicitly (hooks, scripts, future statusline integrations).
- **`found-issues uninstall` now also strips pre-v0.1.7 handwritten snippets** (in addition to the marker-bracketed block). Previously, dogfood-era users who ran the uninstall flow would still have the broken handwritten lines left behind in `~/.claude/statusline.sh`. Reuses the same `fi_strip_legacy_handwritten` helper that powers `install-statusline --migrate`.

### Added

- **13 new bats tests** covering: `--cwd` flag, `CLAUDE_PROJECT_DIR` fallback, all 5 classifier states via `doctor-statusline`, `--migrate` rewrites for `legacy-handwritten` / `installed-broken` / `legacy-and-installed`, idempotency after migration, true e2e proving pre-migration broken renders empty AND post-migration renders the count, and the new `uninstall` legacy-snippet cleanup. 180 tests total (was 167).

### Changed (release-channel consolidation from prior Unreleased section, no plugin code change)

- **Removed standalone marketplace at `AltDoug/found-issues`.** Deleted `.claude-plugin/marketplace.json` from this repo. The single canonical install path is now the aggregator at `AltDoug/claude-plugins`. Why: dual install paths created confusion (e.g. `/plugin marketplace add AltDoug/found-issues` would register under marketplace name `found-issues` while the aggregator registers as `altdoug-plugins`, leading to mismatches in `/plugin marketplace remove` commands). One marketplace, one install path, one canonical name.
- **README + AGENTS.md install instructions** now use `/plugin marketplace add AltDoug/claude-plugins`.
- **CI `json validation` step** no longer validates the removed marketplace.json.
- **Migration for users who installed via the standalone path**: `/plugin marketplace remove found-issues` then `/plugin marketplace add AltDoug/claude-plugins`. The plugin itself doesn't need reinstalling — same code, just a different marketplace registration.

### How existing users pick up the fix

- **v1.0.0/1.0.1 marker-bracketed installs**: `found-issues install-statusline` (no flag — auto-detects + auto-rewrites).
- **Pre-v0.1.7 handwritten installs**: `found-issues install-statusline --migrate` (explicit opt-in for surgical line removal).
- **Not sure**: `found-issues doctor-statusline` first to inspect, then run the recommended command it prints.
- **Auto-discovery**: SessionStart will nudge once per day until fixed.

## [1.0.2] — 2026-05-09

### Fixed

- **`install-statusline` segment now actually renders the count.** v1.0.1 (and every version before it) generated a segment block that called `found-issues status` from the statusline subprocess's cwd — which is **never the workspace dir**. As a result, the statusline counter silently rendered as empty for every user with a multi-line statusline that uses `git -C "$DIR"` rather than `cd` (i.e. the common pattern). The bug was discovered during a public-release dogfood run when the count didn't appear despite the segment block being correctly installed.
- v1.0.2 segment now extracts `workspace.current_dir` from the conventional `$input` JSON variable (the standard Claude Code statusline convention), and `cd`s into that directory before invoking `found-issues status`. Falls back to no-cd behavior if `$input` isn't defined or `jq` isn't available — same as v1.0.1, no regression.
- Both inline and standalone (append) forms updated. To pick up the fix, existing users must run `found-issues uninstall-statusline` then `found-issues install-statusline` (the marker-based idempotency means a fresh install would otherwise no-op).

### Added

- **2 new bats tests** in `tests/cli-statusline.bats`: (1) a structural test asserting the generated segment block contains the cwd handling (greps for `jq -r`, `.workspace.current_dir`, `cd "$__FI_DIR"`); (2) a true end-to-end test that pipes Claude-Code-style JSON input (`{"workspace":{"current_dir":"..."}}`) into the generated statusline.sh and asserts the count renders. The e2e test would have caught this bug before public release. 167 tests total (was 165).

## [1.0.1] — 2026-05-09

### Added

- **Windows support, verified by CI.** Added `windows-latest` to the bats matrix in `.github/workflows/test.yml` — runs under Git Bash. 165/165 tests pass. README now claims Linux + macOS + Windows in the new "Platform support" section. The plugin remains bash-based (`#!/usr/bin/env bash` shebang on every script); on Windows users need Git for Windows installed (Git Bash provides bash + GNU coreutils — near-universal install on Windows dev boxes). WSL also works.
- **README "How to use it day-to-day" section** surfacing the two usage patterns that weren't documented but are the actual day-to-day value: (1) plain-English queries work because `docs/found-issues.md` is auto-loaded into Claude's context every session — no slash command needed for *"what's open?"* / *"show me the critical ones"*; (2) the log can be treated as a work queue — ask an agent to triage and fix the easy ones in batch, the auto-annotate hooks + auto-flip-on-merge close the loop. Without this section, new readers saw a passive logger and missed the active-queue workflow.

### Fixed

- **`/found-issues:setup` picker now labels the statusline option as `(Recommended)`** and lists it first. Without the recommended marker, users habitually tab through the multi-select picker and skip the highest-signal integration. `commands/setup.md` previously described the install mechanics for each option but didn't specify the picker structure — the LLM was generating it ad-hoc with no recommendation cue. Now setup.md explicitly: (1) requires a single multi-select picker, (2) requires `(Recommended)` suffix on the statusline option, (3) requires statusline listed first, (4) requires omitting already-installed options from the picker, (5) requires skipping the picker entirely when both are installed.
- **Renamed `tests/cli-status.bats:49` test** from `"status: plain format uses '·' separator"` to `"status: plain format uses middle-dot separator"`. The Unicode middle dot in the test *name* (not the body) tripped bats' test-name parser on Git Bash for Windows. The body still asserts the `·` character in output — that's the actual contract being tested.

## [1.0.0] — 2026-05-09

**First stable public release.**

`found-issues` is now publicly available. The plugin spent v0.1.0–v0.1.16 in
private development being dogfooded across the author's own work; v1.0.0 is
the public-debut tag. No functional changes since v0.1.16 — same code,
same behavior, same 165-test suite. Just public-OSS hygiene + repo settings.

### Changed

- README "Status & roadmap" updated from stale `v0.1.0 / 122 tests passing` to current `v1.0.0 / 165 tests passing`.
- README slash-commands table now includes `/found-issues:archive` (was shipping since v0.1.8 but undocumented).
- CHANGELOG: added missing reference links for `[0.1.15]` and `[0.1.16]`; updated `[Unreleased]` compare link to `v1.0.0...HEAD`.
- Aggregator (`AltDoug/claude-plugins`): added a one-line note explaining the manifest-name (`altdoug-plugins`) vs repo-name (`claude-plugins`) asymmetry that confused at least one user during install/uninstall.

### Added

- `SECURITY.md` at repo root — vuln-reporting process surfaced as a GitHub Security tab.
- Aggregator now ships `CONTRIBUTING.md` explaining that plugin code lives in plugin repos; PRs against the aggregator just bump `marketplace.json`.
- GitHub repo metadata: topics (`claude-code`, `claude-code-plugin`, `ai-agents`, `issue-tracker`, `markdown`, `developer-tools`) for discoverability.
- Branch protection on `main`: PR-required + passing CI checks before merge.

### Fixed

- Removed first-name reference (`"like Diogo's"`) from the v0.1.11 CHANGELOG entry — privacy cleanup before public flip.

## [0.1.16] — 2026-05-09

### Fixed

- **`/fi` alias now installs deterministically via `found-issues install-fi-alias`.** v0.1.15 setup told the LLM to handcraft `~/.claude/commands/fi.md` from a markdown code block in `commands/setup.md`. On a real install the agent dropped `$ARGUMENTS` — `/fi log src/foo.py:42` would expand to `Run /found-issues:` with the subcommand and arguments lost. Same failure class statusline had pre-v0.1.11 (LLM editing files by hand). v0.1.16 ships dedicated CLI subcommands `install-fi-alias` / `uninstall-fi-alias` so the LLM just calls them — no more handcrafted content.

### Added

- **New CLI subcommands**: `install-fi-alias` (creates `~/.claude/commands/fi.md` with literal `$ARGUMENTS` baked in, idempotent, refuses to overwrite a user-authored `/fi` command) and `uninstall-fi-alias` (removes only if it's ours; preserves user-authored `/fi`).
- **README**: setup.png screenshot in the Installation section showing the optional-integrations picker.
- 10 new bats tests in `tests/cli-fi-alias.bats` covering install, idempotency, no-clobber, parent-dir creation, uninstall, user-authored preservation, no-op, round-trip — and explicitly: *the file contains literal `$ARGUMENTS`* (regression test for the v0.1.15 bug).

### Changed

- `commands/setup.md` Optional 3 now calls `found-issues install-fi-alias` instead of handing the LLM a markdown code block.
- `cmd_uninstall` now delegates `/fi` removal to `cmd_uninstall_fi_alias` so the "is this ours?" heuristic lives in one place — install and uninstall can't drift apart.

## [0.1.15] — 2026-05-09

### Added

- **`found-issues uninstall` cleanup command** and `/found-issues:uninstall` slash wrapper. Claude Code's `/plugin uninstall` removes the plugin itself but leaves plugin-private state behind under `~/.claude/` and `~/.cache/` (no pre/post-uninstall lifecycle hooks in the spec — see anthropics/claude-code#11240). The new command wipes only what we installed, in one go:
  - Statusline segment block in `~/.claude/statusline.sh` (preserves rest of file + executable bit, reuses `uninstall-statusline`)
  - Onboarding marker dir `~/.claude/found-issues/`
  - Mode-detection cache `~/.cache/found-issues/`
  - `/fi` alias at `~/.claude/commands/fi.md` *only if* it contains `Run /found-issues:` (won't touch a user's own `/fi` command)
  - Per-repo `docs/found-issues.md` and `docs/found-issues-archive.md` are intentionally preserved — that's user project data
- Prints `/plugin uninstall found-issues` and `/plugin marketplace remove altdoug-plugins` as next-steps (those can only run from inside Claude Code).
- 8 new bats tests in `tests/cli-uninstall.bats` covering no-op, each cleanup type individually, user's-own-`fi.md` preservation, statusline-block removal preserving rest of file + executable bit, next-steps reminder, and all-4-at-once.

### Why

User feedback during e2e uninstall+reinstall test: *"shouldnt that all be part of the uninstall? why is there left over"* — manual `rm -rf` cleanup is unacceptable UX. Plugin-side leftovers are our problem to solve.

## [0.1.14] — 2026-05-09

### Fixed

- **`install-statusline` and `uninstall-statusline` now preserve executable permission** on `~/.claude/statusline.sh`. Both commands edit via `awk > tmp; mv tmp file`, but `mktemp` creates files at mode 0600 (no execute bit). Without preservation, after running install-statusline the statusline file lost +x → Claude Code couldn't execute it → **statusline silently disappeared entirely** (not just the segment — the whole multi-line statusline). User caught this during a fresh-install e2e test.
- Both commands now `stat` the original mode before editing (cross-platform: BSD `-f '%Lp'` vs GNU `-c '%a'`) and `chmod` it back after. Falls back to `chmod +x` if stat fails.

### Added

- 2 new bats tests asserting executable permission survives both install and uninstall.

## [0.1.13] — 2026-05-09

### Fixed

- **Statusline fallback uses `sort -V` for semver-correct version selection.** v0.1.12's `for` loop iterated glob results and assigned the alphabetically-last match — which picks `0.1.9` over `0.1.10`/`0.1.11` because byte-wise sort puts `9` after `1`. Affects users who have updated through versions and have multiple cached. Now uses `ls -d ... | sort -V | tail -1`.
- **`|| true` on the cache-glob pipeline.** With `set -o pipefail` (common in statusline scripts), `ls -d` returning non-zero on no glob matches propagates through the pipe and triggers `set -e` exit. The fallback would silently kill the entire statusline whenever the plugin wasn't cached. Adding `|| true` after the pipeline makes it safe.

## [0.1.12] — 2026-05-09

### Fixed

- **Statusline integration is now robust to PATH variability.** Both inline and standalone insertion forms now try `found-issues` on PATH first, then fall back to globbing `~/.claude/plugins/cache/*/found-issues/*/bin/found-issues` for the latest installed binary. The statusline runs in a raw shell exec context where the plugin's auto-PATH may not apply (verified empirically — `command -v found-issues` fails in stripped-env subprocess but the cache glob succeeds). Without this fallback, users had a wired-but-silent statusline segment.

### Added

- New bats test asserting both insertion forms emit the `command -v` + cache-glob fallback pattern.

## [0.1.11] — 2026-05-09

### Fixed

- **`install-statusline` now inserts the segment inline on LINE1 when a LINE1 assembly pattern is detected** in `~/.claude/statusline.sh` (multi-line statuslines that build LINE1 across multiple assignments). Previously always appended at end-of-file, which made the segment render as an awkward standalone 4th line instead of inline next to repo/branch. Falls back to standalone-append for simple printf-style statuslines.
- **`commands/setup.md` "already integrated?" check uses the actual marker grep** (`# === found-issues plugin segment ===`), not a generic "found-issues" string match. Previous check produced false positives when the statusline file had any cleanup comments or other references containing the word "found-issues".

### Added

- New bats test confirming inline insertion when LINE1 pattern detected, distinct from the existing standalone-append test.

## [0.1.10] — 2026-05-09

### Added

- **Light first-run onboarding hint.** SessionStart hook now prepends a single italicized line to the user's first response after install: *"found-issues plugin is now active. Run `/found-issues:setup` for orientation + optional integrations."* Then never fires again (marker at `~/.claude/found-issues/.onboarded`). This closes the discoverability gap from v0.1.5: manual installers via `/plugin install` UI never read the README, so they had no signal that `/found-issues:setup` existed. The v0.1.4 verbose-directive approach was rejected as too "sloppy" (full block hijacked first response). v0.1.10 is the middle ground — visible enough to discover, light enough to not derail.

## [0.1.9] — 2026-05-09

### Changed

- **Archive is now enforced by default.** Sync auto-runs `archive` after the closure pass, surfacing output only when entries actually moved. Without enforcement, users forgot the command existed and active files grew unboundedly. Matches the rest of the plugin's "just works" model (sync auto-flips, format-enforcer auto-blocks, stop-reminder auto-fires).
- Opt-out via `export FOUND_ISSUES_AUTO_ARCHIVE=off`. When disabled, sync prints a hint instead so users still discover the command.

### Added

- 3 new bats tests covering auto-archive behavior (default-on, opt-out, no spurious output).

## [0.1.8] — 2026-05-09

### Added

- **`/found-issues:archive` command + `found-issues archive` CLI subcommand** — moves old `[fixed]` entries to `docs/found-issues-archive.md`. Triggers when EITHER threshold met:
  - Days: `(fixed: YYYY-MM-DD)` older than 30 days (default, `--days=N` to override)
  - Count: total `[fixed]` entries exceed 50 (default, `--count=N` to override) — oldest move first
- `--dry-run` flag previews what would move without modifying files
- Archive file is append-only — the plugin never modifies it after writing
- Open + deferred entries are never touched
- Sync now prints a one-line hint when archive thresholds are exceeded, so users discover the command organically
- 9 new bats tests covering all archive paths

### Why

Real-world entry rate during active development is ~25/day per repo, not "50–200/year" as initially scoped. At that pace, files grow fast and the active file becomes harder to scan. Archive keeps the active file lean while preserving full closure history in a separate append-only file. Single-source-of-truth model preserved (one active + one archive, both readable, no synchronization across multiple status-split files).

## [0.1.7] — 2026-05-09

### Added

- **`found-issues install-statusline`** — deterministic CLI subcommand that appends a marker-bracketed segment block to `~/.claude/statusline.sh`. Replaces the prior approach of asking Claude to read and edit the file in setup.md, which introduced variability across users (some got the `|| true` guard, some didn't). Idempotent (re-runs detect existing install via marker), uses `if/fi` not `&& chains` (so the block's final exit code is always 0), pre-pads the file's trailing newline if missing.
- **`found-issues uninstall-statusline`** — removes the marker block cleanly. Verified byte-identical-to-original via test.
- 8 new bats tests covering install/uninstall edge cases (missing file, idempotency, set -e survival, byte-identical roundtrip).

### Changed

- `commands/setup.md` no longer asks Claude to edit the statusline file. Setup just calls `found-issues install-statusline` after the user opts in. Removes the variability where Claude could miss the `|| true` guard and brick the user's statusline.

## [0.1.6] — 2026-05-08

### Fixed

- **Statusline integration safety**: `setup.md` now enforces `|| true` on the `found-issues status` command substitution. Prevents a `set -e` / `set -euo pipefail` statusline script from dying when the found-issues CLI isn't on PATH (the statusline runs as a raw shell exec outside Claude Code, where the plugin's auto-PATH doesn't apply). Also instructs Claude to insert inline at the LINE1 assembly point rather than appending, so the segment renders in the correct position.

## [0.1.5] — 2026-05-08

### Removed

- **Auto-firing onboarding** in SessionStart hook (added in v0.1.3, made visible in v0.1.4). Forcing every user's first prompt to be hijacked by an orientation block is bad UX. Onboarding belongs in the install ritual, not in a context hijack.

### Changed

- **Install ritual now four commands:** `/plugin marketplace add`, `/plugin install`, `/reload-plugins`, `/found-issues:setup`. Setup is the canonical onboarding moment — run during install, not later. README and AGENTS.md updated to make this explicit.
- AGENTS.md tells installing AIs to run all four steps; if the user already installed the first two themselves, the AI recommends `/found-issues:setup` immediately rather than waiting.

## [0.1.4] — 2026-05-08

### Fixed

- **First-run onboarding now actually visible.** SessionStart hook stdout is injected into Claude's *context*, not displayed to the user. v0.1.3's banner-style output got read by Claude but never spoken to the user. v0.1.4 reframes the output as a directive *to* Claude — telling the assistant to surface the orientation block at the top of its very next response. The user reliably sees the message now.

### Changed

- `commands/setup.md` statusline integration is now an actionable offer instead of just informational. Setup detects whether the user has a `~/.claude/statusline.sh`, asks for consent, then wires the segment append automatically. Detects existing counters to avoid duplicates.

## [0.1.3] — 2026-05-08

### Added

- **First-run onboarding nudge**: SessionStart hook prints a one-time orientation message inviting the user to run `/found-issues:setup`. Marker at `~/.claude/found-issues/.onboarded` blocks repeats. Without this, new users had no signal that `/found-issues:setup` existed.

### Changed

- `AGENTS.md`: install instructions now tell the installing AI to recommend `/found-issues:setup` after install (covers the agentic-install path; the SessionStart nudge covers the manual-install path)
- `commands/setup.md`: setup explicitly writes the onboarding marker on completion

## [0.1.2] — 2026-05-08

### Fixed

- **Stop-hook smart-fire**: only requires the `<!-- found-issues-checked: ... -->` marker on assistant turns that included substantive tool use (Edit/Write/MultiEdit/Bash/NotebookEdit). Pure-conversation turns (greetings, Q&A, brainstorm) no longer get blocked. This was the right behavior all along — a "Hello" reply has no code-change context to notice issues against.
- `bin/found-issues` `FI_VERSION` constant synced to manifest version (was hardcoded `0.1.0` regardless of release)

## [0.1.1] — 2026-05-08

### Fixed

- `marketplace.json` source schema corrected (`source: github, repo: owner/name` per Claude Code spec — previous `type/owner/repo` form failed install)
- `marketplace.json` missing required top-level `name` and `owner` fields
- `plugin.json` removed redundant `"hooks": "./hooks/hooks.json"` field — the standard `hooks/hooks.json` auto-loads via convention; explicit reference caused duplicate-load error on `/reload-plugins`

### Changed

- GitHub owner renamed `DougBTW` → `AltDoug` in all canonical refs (URLs, badges, LICENSE copyright, format-spec examples)

## [0.1.0] — 2026-05-08

Initial release. Built across 7 PRs in a single design + implementation
sprint.

### Added

**Plugin packaging**
- Claude Code plugin manifest (`.claude-plugin/plugin.json`)
- Marketplace listing (`.claude-plugin/marketplace.json`) for `/plugin marketplace add`
- Auto-loading rules skill (`skills/rules/SKILL.md` with `disable-model-invocation: true`)
- Hook event registration (`hooks/hooks.json`) using `${CLAUDE_PLUGIN_ROOT}`

**Slash commands** (all namespaced under `/found-issues:`)
- `/found-issues:log` — append a new `[open]` entry
- `/found-issues:sync` — annotation-driven flip + tombstone close + AI verification of unannotated entries
- `/found-issues:annotate-pr` — append `(PR: org/repo#N)` to matching entries
- `/found-issues:annotate-commit` — append `(commit: <sha>)` to matching entries (defaults to HEAD)
- `/found-issues:promote` — list branch-only entries needing consolidation
- `/found-issues:status` — print counters (critical / issues / in PR / stale)
- `/found-issues:setup` — first-run orientation

**Hooks**
- `format-enforcer.sh` (PreToolUse Write/Edit/MultiEdit) — mode-aware: hard-block in github-pr/github-direct, warn in git, off in local
- `session-start.sh` (SessionStart) — runs sync, injects `[open]` entries into context, prints count
- `stop-reminder.sh` (Stop) — forces `<!-- found-issues-checked: ... -->` marker on every assistant turn
- `post-pr-create.sh` (PostToolUse Bash) — surfaces matching entries after `gh pr create`
- `post-git-commit.sh` (PostToolUse Bash) — surfaces matching entries after `git commit`
- `pre-branch-delete.sh` (PreToolUse Bash) — hard-blocks branch deletion if entries unpromoted
- `pre-commit.sh` — per-repo git pre-commit hook (opt-in via `found-issues install-precommit` — planned)

**CLI** (`bin/found-issues`)
- All subcommands above plus `--version` and `--help`
- Three output formats for `status`: `segment` (ANSI), `plain`, `json`
- Lib resolution priority: `$FOUND_ISSUES_LIB_DIR` → `$CLAUDE_PLUGIN_ROOT/lib` → relative to bin/

**Shared libraries** (`lib/`)
- `canonicalize.sh` — path normalization, symptom canonicalization, dedup keys
- `parse-entries.sh` — file finding, entry parsing, count helpers
- `detect-mode.sh` — auto-detect mode with 1h per-repo cache

**Documentation**
- `README.md` with install, what-it-does, comparison table, format spec, modes
- `docs/format-spec.md` — canonical format with regex patterns
- `docs/architecture.md` — component map and data flow
- `docs/modes.md` — four-mode detection and behavior matrix
- `docs/faq.md` — common questions
- `docs/demo-storyboard.md` — VHS tape file for the demo GIF
- `AGENTS.md` — install instructions for AI agents
- `CONTRIBUTING.md` — contribution process

**CI / quality**
- 122 bats tests covering lib, CLI, hooks
- GitHub Actions matrix on Linux + macOS
- JSON manifest validation
- Advisory shellcheck

### Format spec — v1 lock-in

```
- [STATUS] [!] YYYY-MM-DD path:line — symptom (suggested: fix) [(PR: org/repo#N) | (commit: SHA)] [(fixed: YYYY-MM-DD)] [(verified: ai|review)]
```

- Statuses: `open`, `deferred`, `fixed` (lowercase only)
- `[!]` is the critical flag (separate token from status)
- ` — ` is U+2014 em-dash with spaces (not hyphen)
- Path can be absent for abstract entries
- Multiple `(PR: ...)` and `(commit: ...)` annotations allowed per entry

### Known limitations

- `detect-mode` `github-pr` vs `github-direct` distinction requires `gh` CLI authenticated
- Squash-merge / rebase-merge can break commit-annotation closure (workaround: also annotate with PR)
- Format-enforcer pattern lists in `format-enforcer.sh` and `pre-commit.sh` are duplicated (refactor to `lib/validate.sh` planned)
- No interactive setup wizard; `/found-issues:setup` is informational only

### Untested in CI (smoke-tested only)

- `post-pr-create.sh` end-to-end against a live PR
- `session-start.sh` integration with Claude Code's actual SessionStart event
- Skill auto-loading behavior in a real session
- `gh pr view` JSON output parsing edge cases

These are exercised in dogfood usage rather than CI.

<!-- v0.1.x versions were private-development releases. v1.0.0 is the first
     publicly tagged release on GitHub. The CHANGELOG retains v0.1.x entries
     for transparency about how the plugin was built. -->

[Unreleased]: https://github.com/AltDoug/found-issues/compare/v1.0.2...HEAD
[1.0.2]: https://github.com/AltDoug/found-issues/releases/tag/v1.0.2
[1.0.1]: https://github.com/AltDoug/found-issues/releases/tag/v1.0.1
[1.0.0]: https://github.com/AltDoug/found-issues/releases/tag/v1.0.0
