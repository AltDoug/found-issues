<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-lockup-dark.png">
    <img src="assets/brand/logo-lockup-light.png" alt="found-issues" width="300">
  </picture>
</h1>

> Your AI agent has a blind spot. **found-issues** is the Claude Code
> and Codex plugin that makes it log, track, and auto-close the bugs it
> would otherwise shrug at.

[![tests](https://github.com/AltDoug/found-issues/actions/workflows/test.yml/badge.svg)](https://github.com/AltDoug/found-issues/actions/workflows/test.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Claude Code plugin](https://img.shields.io/badge/Claude%20Code-plugin-orange.svg)](https://docs.claude.com/en/docs/claude-code/plugins)
[![Codex plugin](https://img.shields.io/badge/Codex-plugin-black.svg)](AGENTS.md#installing-for-codex)

**7 lifecycle hooks · 14 slash commands · [2,000+ Bats tests on Linux and macOS](CONTRIBUTING.md#testing) · zero manual bookkeeping**

![demo](hero.gif)

**Without found-issues:**

> *"Note: `parseConfig` swallows JSON errors silently — pre-existing, not
> related to our change. Continuing with the refactor."*

The observation is gone the moment the session ends.

**With found-issues:**

> *"Out of scope for this task — logging it."*

```
- [open] 2026-07-10 src/config.ts:88 — parseConfig swallows JSON errors (suggested: rethrow with path context)
```

The statusline ticks to `1 issue`, the entry survives every future
session, and it flips to `[fixed]` on its own the day a PR fixing that
line merges.

## Install

For the current 3.x plugin, check that Bash, Git and `jq` are on your PATH.
Run `jq --version` first. If it fails, install jq before setup. GitHub PR
features also need an authenticated `gh`. The [4.0 development preview](v4/README.md)
is separate and does not replace this installation.

### Claude Code

Run these in Claude Code, then start a new session.

```
/plugin marketplace add AltDoug/claude-plugins
/plugin install found-issues
```

The plugin starts tracking in the new session. Run setup once to choose
how to see open issues.

```
/found-issues:setup
```

Setup offers a statusline counter, a `/fi` shortcut and a Git pre-commit
hook. See [install notes](#install-notes) for SSH errors, updates and removal.

### Codex

Run this block in Bash or zsh. It uses the path returned by Codex, so it
works before `found-issues` is on your PATH. Tested with Codex CLI 0.179.0.

```bash
jq --version &&
codex plugin marketplace add AltDoug/claude-plugins &&
fi_install=$(codex plugin add found-issues@altdoug-plugins --json) &&
fi_root=$(jq -ers 'select(length == 1) | .[0]
  | select(.pluginId == "found-issues@altdoug-plugins")
  | .installedPath | select(startswith("/") and length > 1)' <<<"$fi_install") &&
fi_cli="$fi_root/bin/found-issues" &&
"$fi_cli" install-codex-hooks --codex-home "${CODEX_HOME:-$HOME/.codex}"
```

Start a fresh Codex session and open `/hooks`. For 3.x, review the **user**
entries that start with `env FOUND_ISSUES_HARNESS=codex`. These include
Codex patch handling. Leave the duplicate plugin entries off. Trust only
commands you recognize. Use `$fi-status` to check the shared Markdown ledger.

To check wiring and trust from the same terminal, run
`FOUND_ISSUES_CODEX_HOME="${CODEX_HOME:-$HOME/.codex}" "$fi_cli" doctor`.
When upgrading to 3.16, rerun the block and review the prompt and T3 entries.
See [Codex installation and removal](AGENTS.md#installing-for-codex).

### Gemini via Antigravity CLI

With an authenticated `agy`, run `agy models` to check available Gemini IDs.
Select `found-issues config autofix.engine agy` for an opted-in repository.
The fixer edits in the worktree. The parent runs tests and a separate
read-only Gemini call reviews each patch. Use `found-issues doctor` to
check the engine, models and limits.

In T3, an Antigravity plugin bridge that maps the native events to
Claude-format hooks and sets `AGENT_HARNESS=antigravity` also supports
automatic selection, ledger context and the `fi-*` skills from
`codex-skills/`. The bridge is external to this plugin. Without it the
CLI and explicit engine still work, but native hooks are not installed.
This targets Google's `agy` CLI, not the older standalone `gemini` executable.

## Quick start

**Keep sensitive details out of the ledger.** Anyone who can read a commit
can read its `docs/found-issues.md`. Entries can enter your agent's context.
If you use model-assisted fixes or review, your provider can also receive
source code, diffs and test output. Omit secrets, customer data and private
security disclosures. Use a private reporting channel for sensitive bugs.

Try asking your agent in an open project.

> *"What's open in found-issues?"* · *"Show me the critical ones"* ·
> *"What evidence do we have for the first one?"*

At the start of each new session the hook loads the agent rules and a short
ledger summary. Claude Code shows a file's open issues when you first read or edit
it. The Codex user hook checks successful patches. You can ask in plain
English or run `found-issues list` for the open issues.

## What it does

The agent maintains a `docs/found-issues.md` file in each repo:

```
- [open] 2026-05-08 lib/foo.py:42 — null check missing (suggested: add guard)
- [open] [!] 2026-05-08 src/auth.ts:88 — leaks token in error (suggested: redact)
- [open] 2026-05-08 src/queue.py:12 — race on flush (PR: org/repo#42)
- [fixed] 2026-05-06 src/auth.ts:88 — race on session refresh (PR: org/repo#41) (fixed: 2026-05-08)
```

The closure loop runs **on its own**:

| When | What happens |
|---|---|
| Claude notices an out-of-scope issue | Logs it via `/found-issues:log` per the [rules](skills/rules/SKILL.md) injected at session start |
| Claude opens a PR addressing an entry | Hook writes a non-closing suggestion on line-matched entries and prints the `/found-issues:annotate-pr <N> --pick` command that confirms the ones the PR fixes |
| Claude commits a fix directly to main | Same, with `/found-issues:annotate-commit <sha> --pick` |
| PR merges or commit lands on main | Background sync flips `[open]` → `[fixed]` automatically — instantly when merged from inside the session, within ~10min for external merges, always at the next `SessionStart` as a fallback |
| Referenced file/line is deleted | Tombstone detection auto-closes the entry |
| Branch with un-promoted entries about to be deleted | `pre-branch-delete` hook blocks until `/found-issues:promote` runs |

You see a count at session start, and in your statusline:

![statusline showing 1 issue count](statusline.png)

The file stays accurate. `[fixed]` history accumulates as a record.

## Why not just tell Claude to log issues?

A CLAUDE.md rule gets you the logging — for a while. It doesn't get you:

- **Enforcement.** Hooks reject malformed entries, block branch deletion
  while entries would be orphaned, and re-prompt the check every working
  turn — the discipline survives long sessions and model drift, because
  it's mechanical, not remembered.
- **A closure loop.** Entries flip to `[fixed]` automatically when the
  fixing PR merges, or when the cited code is deleted. Prompt-only
  logging accumulates a stale file nobody trusts.
- **Visibility.** The statusline counter (`3 critical · 12 other`) keeps
  known debt in your face instead of in a file nobody opens.
- **The ledger fixes itself.** `/found-issues:fix` re-verifies every open
  entry against the *current* code, triages what's genuinely
  auto-fixable, fixes on a branch with tests, and ships a precisely
  annotated PR — with the guardrails (never re-fix ghosts, never guess
  at externally-gated fixes, never over-annotate) a bare prompt can't
  encode.

How it differs from Linear / Jira / Backlog.md: [`docs/faq.md`](docs/faq.md).

## Slash commands

All namespaced under `/found-issues:` (Claude Code plugin convention):

| Command | Use |
|---|---|
| `/found-issues:log <path:line> — <symptom>` | Log a new entry (Claude does this proactively) |
| `/found-issues:sync` | Reconcile with PR/commit history + AI-verify unannotated entries |
| `/found-issues:fix [--auto] [--only <path>]` | Verify, triage, and fix the open entries — gated batch-fix that ships an annotated PR (`--auto` skips the gate, auto-fixable bucket only) |
| `/found-issues:annotate-pr <N>` | Link an entry to a PR (auto-prompted by hooks) |
| `/found-issues:annotate-commit [<sha>]` | Link an entry to a commit (defaults to HEAD) |
| `/found-issues:defer <path:line> [--reason <text>]` | Mark an entry as deferred (suppress from counter) |
| `/found-issues:promote-deferred <path:line>` | Promote a `[deferred]` entry back to `[open]` |
| `/found-issues:promote` | Carry branch-only entries into main before branch deletion |
| `/found-issues:status` | Print current counts |
| `/found-issues:decide` | List the questions blocking `(decide: …)` entries, or record an answer (v3) |
| `/found-issues:archive` | Move old `[fixed]` entries to `docs/found-issues-archive.md` (50-entry / 30-day thresholds) |
| `/found-issues:setup` | Optional first-run orientation |
| `/found-issues:doctor` | General health check — CLI, statusline, gh, mode, hook opt-outs, issues file |
| `/found-issues:uninstall` | Clean up plugin-private state before `/plugin uninstall` |

`/found-issues:setup` offers an optional `/fi` shortcut so `/fi log
src/foo.py:42 — bug` works as a shortcut for the full namespaced form.

## Auto-fix (opt-in, v3)

Off by default. With `found-issues config autofix true` in a GitHub repo
(`gh` signed in, a test command), entries tagged `(fix: small)` are fixed
in the background, each in its own worktree, branch and PR; when 5 are
fixable (setup lets you pick 5, 10, 20 or any number), one sweep fixes up
to 8 in a single PR. Each fix must pass the repo's tests and a read-only
reviewer model. A run whose tests already fail before any change ends at
once, before it spends anything, and a sweep whose PR could not be pushed
keeps its branch and retries. The fix starts from, and its
PR opens into, the branch your session is working on (its landing branch),
not always the default branch; a file with uncommitted or unpushed changes
in your checkout waits until you push it.

- **Fix PRs merge themselves** — no human approves them.
- **Runs bill your Claude, Codex or Gemini account, including in the background.**
  Default caps per repo: 5 spot fixes and 1 sweep a day. There is no dollar
  cap unless you set one (`found-issues config autofix.runBudget <usd>`,
  `autofix.sweepBudget <usd>`). Codex runs use pinned models (`gpt-6.1-sol`
  for fixing, `gpt-6-astra` for verifying; `inherit` keeps your own) and can
  stop at a token cap (`autofix.codexRunTokens`, `autofix.codexSweepTokens`).
  For Gemini use `autofix.agyRunTokens` and `autofix.agySweepTokens`.
- **Slow test suite?** Set `autofix.sweepTestCommand` to a trusted focused
  check for each entry. A sweep still needs a passing full baseline and
  a passing final suite before publication. Unset it to keep full checks
  between every fix.
- **Check outcomes** with `found-issues autofix report --days 7`. Add
  `--all` to include every repo with local runs. Add `--check-prs` to
  look up PRs without a local merge receipt on GitHub. The default report
  works offline. It counts a sweep as one job and lists the number of
  fixes in merged PRs separately. A merge into a session branch does
  not guarantee the fix has reached the default branch.
- See it: `🔧N` (running) and `❓N` (decisions waiting) in the statusline,
  `found-issues autofix status`, a "since last session" line at session
  start, and `found-issues doctor`.
- Readiness: auto-fix only queues where a test command exists, and sizes
  its run limit from the measured suite. A repo that cannot run it gets one
  "Auto-fix is waiting in this repo" line at session start; `found-issues
  autofix ready` shows why.
- It stays out of the way: one auto-fix test run at a time per machine,
  across every repo, and at lower CPU priority (`autofix.testSlot`,
  `autofix.niceness`).
- Stop it: `found-issues autofix off` (every repo), `found-issues autofix
  cancel <id>` (one run), `FOUND_ISSUES_AUTOFIX=off` (one shell).

`/found-issues:setup` walks through it. Design:
[`docs/superpowers/specs/2026-10-03-autofix-v3-design.md`](docs/superpowers/specs/2026-10-03-autofix-v3-design.md).

## Use the count as soft pressure

When the statusline reads `3 critical · 12 other`, it's a constant
reminder there's known work waiting. The critical flag (`[!]`) bubbles
drop-everything items to the top.

## Deferring recurring issues

`[deferred]` is a first-class state — tracked in the file, suppressed
from the statusline counter, and flagged when it recurs. Touch a
deferred entry enough times and the plugin nudges you to promote it
back to `[open]`. Critical entries auto-promote. Re-defer escalates the
nudge threshold geometrically (loop prevention). Full lifecycle:
[`docs/deferring.md`](docs/deferring.md).

## Format

Entries are markdown checklist lines:

```
- [STATUS] [!] YYYY-MM-DD path:line — symptom (annotations…)
```

Statuses are `open` / `deferred` / `fixed`. `[!]` is the optional critical flag. Annotations like `(PR: org/repo#N)` and `(commit: <sha>)` are optional but enable auto-flipping. Full grammar, regex, and edge cases: [`docs/format-spec.md`](docs/format-spec.md).

## Workflow modes

Auto-detects 4 modes per repo: `local`, `git`, `github-direct`, `github-pr`. Mixed workflow (sometimes PR, sometimes direct push) is fully supported — mode just sets the default closure mechanism. Detection logic, mode table, and edge cases: [`docs/modes.md`](docs/modes.md).

## Platform support

| OS | Shell | Status |
|---|---|---|
| Linux (Ubuntu) | bash | ✅ Supported |
| macOS | bash | ✅ Supported |
| Windows 11 | Git Bash | ⚠️ Works, not CI-tested — the maintainer runs auto-fix on it daily |

The CLI and hooks are bash-based, so on Windows you need a bash
interpreter — that's what [Git for Windows](https://gitforwindows.org/)
(Git Bash) provides. WSL works too. CI runs the full test suite on Linux
and macOS; the Windows leg was retired 2026-08-28 (it was the costliest
runner). The Windows-compat code and the ASCII test-name guard remain,
the maintainer's Windows 11 box runs found-issues and auto-fix every day,
and a Windows regression report is welcome.

## Status

**v3.16.1** — opt-in auto-fix and auto-sweep on top of the ledger;
actively developed and dogfooded (this repo's own ledger is maintained by
the plugin). End-to-end runtime probes exercise the generated statusline
shims against synthetic Claude Code stdin on every CI run, and stand-in
`claude`/`codex`/`agy`/`gh` binaries drive the auto-fix flows in CI. Upgrading
from 2.x: [`docs/versioning.md`](docs/versioning.md#300--breaking-changes).

Have a use case the plugin doesn't cover? [Open an issue](https://github.com/AltDoug/found-issues/issues/new).

## Docs

- [`docs/architecture.md`](docs/architecture.md) — how the pieces fit together
- [`docs/format-spec.md`](docs/format-spec.md) — canonical entry format
- [`docs/modes.md`](docs/modes.md) — workflow modes and detection
- [`docs/deferring.md`](docs/deferring.md) — defer lifecycle, recurrence detection, loop prevention
- [`docs/configuration.md`](docs/configuration.md) — every env-var opt-out and tunable
- [`docs/versioning.md`](docs/versioning.md) — SemVer rules + when to bump which segment
- [`docs/faq.md`](docs/faq.md) — common questions, including "how is this different from Linear / Jira / Backlog.md / claude-mem?"
- [`AGENTS.md`](AGENTS.md) — instructions for AI agents installing this
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — how to propose changes
- [`CHANGELOG.md`](CHANGELOG.md) — version history

## Install notes

<details>
<summary>Install fails with <code>Permission denied (publickey)</code>?</summary>

Claude Code's `/plugin install` currently shells out to git over SSH
for some marketplaces. Users without an SSH key set up for GitHub
will hit `Permission denied (publickey)` (even though
`/plugin marketplace add` worked — that fetch uses HTTPS).

Two paths forward:

1. **Set up SSH for GitHub.** Run `gh auth setup-git` or follow
   [GitHub's SSH key guide](https://docs.github.com/en/authentication/connecting-to-github-with-ssh).
2. **Refresh the marketplace.** As of v1.2.0, the `altdoug-plugins`
   marketplace metadata uses an explicit HTTPS clone URL. Re-run
   `/plugin marketplace add AltDoug/claude-plugins` to pick up the
   updated source, then retry `/plugin install found-issues`.

</details>

<details>
<summary>Updates and uninstall</summary>

**Auto-update (recommended).** Run `/plugin`, open the **Marketplaces**
tab, pick `altdoug-plugins`, choose **Enable auto-update**. New versions
land silently at session start.

**Manual update:**

```
/plugin marketplace update altdoug-plugins
/plugin update found-issues
```

**Uninstall — order matters.** Run our cleanup *before* the platform
uninstall, or plugin-private state (statusline segment, `/fi` alias,
mode cache) will be orphaned in `~/.claude/`:

```
/found-issues:uninstall                            # 1. plugin's own cleanup
/plugin uninstall found-issues                     # 2. platform uninstall
/plugin marketplace remove altdoug-plugins         # 3. (only to remove the marketplace too)
```

Per-repo `docs/found-issues.md` files are intentionally preserved —
they're your project data.

</details>

## Contributing

Issues and PRs welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the
process. Quick PRs (typo fixes, small bugs) ship faster than big
proposals — for those, please open an issue first to discuss the design.

## License

MIT — see [LICENSE](LICENSE).

## Author

[AltDoug](https://github.com/AltDoug)
