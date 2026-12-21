# Configuration

Every plugin behavior that's tunable from the environment is listed here.
Set an env var in your shell rc (`~/.zshrc`, `~/.bashrc`) so it persists
across sessions; set it inline (`FOO=bar found-issues …`) for one-off
overrides.

> The plugin runs sensible defaults out of the box — most users never
> touch this page. Reach for it when a hook is too loud / too quiet, or
> when a default threshold doesn't match your team's cadence.

## Hook opt-outs

The plugin registers 7 hooks in `hooks/hooks.json` (see
[architecture](architecture.md) for the full table): `format-enforcer`,
`pre-branch-delete`, `post-bash-dispatch`, `first-touch` (it has no switch
in this table), `session-start`,
`stop-reminder`, and `prompt-nudge` (it delivers the stop-reminder's
non-blocking reminder and is off whenever that is). `post-bash-dispatch` is a router — it fires on every
PostToolUse `Bash` call and dispatches up to three independent routes
(auto-annotate after `gh pr create`, auto-annotate after `git commit`,
background sync after `gh pr merge`/`close`/`reopen`), so it has two
route-scoped opt-outs (`FOUND_ISSUES_AUTO_ANNOTATE`,
`FOUND_ISSUES_POST_PR_STATE`) instead of one whole-hook switch. Three
hooks (`stop-reminder`, `pre-branch-delete`, `format-enforcer`) have a
whole-hook `=off` switch, listed below alongside the route-scoped
switches, the opt-in git pre-commit hook's, and the SessionStart hook's
auto-migration switch. `session-start` and `post-bash-dispatch` are
informational/additive and never block a tool call, on top of their
individual opt-outs.

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_STOP_REMINDER` | `on` | The Stop hook that asks the model, once per session after a substantive turn (Edit / Write / MultiEdit / a mutating Bash), whether it noticed anything out of scope. `on` (default since 3.10.0) is silent: the `UserPromptSubmit` hook (`prompt-nudge.sh`) hands one reminder to the model with your next prompt, nothing is shown to you and no reply marker is asked for. `block` restores the visible pre-3.10.0 behavior: in a session that edited code (an Edit / Write / MultiEdit / NotebookEdit on a path that is not `.md` / `.mdx` / `.markdown` / `.txt` / `.rst` / `.adoc`) the Stop is blocked once and the model must end its reply with `<!-- found-issues-checked: ... -->`; Claude Code shows that block as a "Stop hook error". On Codex the default is silent as well, with a one-time next-prompt reminder after a successful patch; `block` there blocks once per session on any turn that used a tool (Codex cannot tell an edit from a read) and asks for the same marker. `off` turns the check off. |
| `FOUND_ISSUES_STOP_REMINDER_EVERY_TURN` | `off` | `on` brings back the pre-2.8.0 behavior: a block on every substantive turn without the marker, code edit or not (implies `FOUND_ISSUES_STOP_REMINDER=block`). |
| `FOUND_ISSUES_REMINDER_VERBOSITY` | `auto` | Stop-hook message verbosity. `full` (8-line educational form), `terse` (1-line form), or `auto` (terse iff `~/.claude/found-issues/.onboarded` exists). |
| `FOUND_ISSUES_PROMOTE_GUARD` | `on` | The `pre-branch-delete` hook that hard-blocks `git branch -d` / `--delete` / `gh api ... DELETE` when the branch has `[open]` entries whose dedup key isn't on `main`. Set to `off` for a one-shot bypass (`FOUND_ISSUES_PROMOTE_GUARD=off git branch -D ...`). The inline prefix form is parsed from the command string itself, so it works inside Claude Code's Bash tool (where the hook subprocess otherwise would not inherit per-command env). The guard also auto-skips when the default branch does not track the issues file — repos using per-developer-local (gitignored) `docs/found-issues.md` get an exit-0 with a one-line note rather than a block. |
| `FOUND_ISSUES_FORMAT_ENFORCER` | `on` | The `PreToolUse` format-enforcer that validates entries written via `Write` / `Edit` / `MultiEdit`. In `local` mode it's already off; in `git` mode it warns-only; in `github-*` modes it hard-blocks. Set to `off` to disable globally. |
| `FOUND_ISSUES_PRE_COMMIT` | `on` | The optional per-repo `pre-commit.sh` git hook (installed manually: `cp <plugin-root>/hooks/pre-commit.sh .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit` — there is no installer subcommand). Same validation rules as the in-Claude-Code enforcer but at git commit time. Set to `off` to disable. |
| `FOUND_ISSUES_AUTO_ARCHIVE` | `on` | The auto-archive that runs after every explicit `/found-issues:sync`. The unattended syncs (SessionStart, statusline autosync, the post-merge hook) never archive, whatever this is set to. Moves old `[fixed]` entries to `docs/found-issues-archive.md` per the count + days thresholds. Set to `off` if you'd rather control archiving manually via `/found-issues:archive`. |
| `FOUND_ISSUES_AUTO_ANNOTATE` | `on` | The `post-bash-dispatch` routes that auto-annotate after `gh pr create` (or a pull request opened with T3 Code's `pull_request_create` tool) / `git commit`. A single `[open]` entry whose cited line the PR/commit diff actually touches gets a non-closing suggestion, `(PR-auto: org/repo#N)` / `(commit-auto: <sha>)`, printed with the `--pick` command that confirms it; only `--pick` writes the closing `(PR: ...)` / `(commit: ...)` token. Entries needing judgment are surfaced as a candidate list instead. Set to `off` to fall back to the pre-2.0 behavior: the hook only prompts (`found-issues annotate-pr <N> --pick <loc>` / `found-issues annotate-commit <sha> --pick <loc>`), annotating nothing itself. |
| `FOUND_ISSUES_AUTO_ANNOTATE_MAX` | `3` | Mass-touch guard for `--hook-auto` mode. If a single PR or commit would silently auto-annotate more than this many entries (a sweep PR line-matching everything — the shape of the 2026-07-09 over-annotation incident), the hook annotates none of them and surfaces the full candidate list for manual `--pick`/`--all` instead. |
| `FOUND_ISSUES_POST_PR_STATE` | `on` | The `post-bash-dispatch` route that fires `found-issues sync` in the background after `gh pr merge` / `gh pr close` / `gh pr reopen`. In Claude Code, a T3 `pull_request_merge` result of `merged` in this checkout’s GitHub repo also starts sync. An armed auto-merge waits for the next sync. Lets the statusline reflect the new state immediately instead of waiting for the next session start. Set to `off` to disable just this route — the hook's annotation routes above keep running. |
| `FOUND_ISSUES_AUTO_MIGRATE` | `on` | The SessionStart auto-migration of broken statusline marker blocks (v1.4.x POSIX-only and v1.5.0–v1.5.5 `--cwd`-less custom targets). Set to `off` to keep session start fully hands-off and migrate manually via `found-issues install-statusline --target <path> --apply`. |
| `FOUND_ISSUES_SESSION_CONTEXT` | `standard` | What the SessionStart hook injects. Unset or any unknown value means `standard`. `standard` (default since 3.4.0): the full rules, the counts, critical entries (up to 5) and up to 3 entries whose path is not a file in the repo; each file's entries appear when the agent first opens or edits it (first-touch hook). `lean`: the same entry block with only a ~1 KB core of the rules (opt-in; it logged fewer planted bugs in the 3.4.0 eval). `full`: the 3.3.x behaviour, the full rules and up to `FOUND_ISSUES_SESSION_INJECT_MAX` entries. |
| `FOUND_ISSUES_SESSION_INJECT_MAX` | `15` | Only with `FOUND_ISSUES_SESSION_CONTEXT=full`: caps how many `[open]` entries the SessionStart hook injects into context. Critical (`[!]`) entries are always injected in full; the newest non-critical entries fill the remaining slots up to this cap; anything past the cap is summarized as a one-line count instead of injected verbatim. Raise it for repos with a large deliberate backlog you want fully visible every session; lower it to shrink the SessionStart token cost. |
| `FOUND_ISSUES_SEGMENT_AUTOSYNC` | `on` | Throttled in-segment background sync (default once per 10 min). Triggered from `found-issues status --format=segment` — runs detached, statusline returns immediately. Set to `off` to disable the auto-refresh entirely. |
| `FOUND_ISSUES_HOOK_GATES` | `on` | Zero-fork relevance gates in front of the two Bash hooks (`pre-branch-delete`, `post-bash-dispatch`): a command that cannot be a branch delete, a commit or a `gh pr create/merge/close/reopen` exits 0 before any `jq`/`sed`/subshell. Each gate tests a necessary condition of its hook's own matchers, so it changes no outcome. Set to `off` to run the full hooks on every Bash call (debugging). |

Example — silence the Stop reminder and disable auto-archive, but keep
everything else:

```bash
export FOUND_ISSUES_STOP_REMINDER=off
export FOUND_ISSUES_AUTO_ARCHIVE=off
```

### Stop hook auto-skip for non-interactive sessions (v1.5.5+)

The Stop hook also auto-skips when Claude Code is running outside an
interactive `cli` session. Claude Code sets `CLAUDE_CODE_ENTRYPOINT` to:

- `cli` — interactive terminal session (the hook fires; operator is watching)
- `sdk-cli` — headless `claude -p` invocations (the hook skips)
- other values (`sdk`, future entrypoints) — direct SDK use (the hook skips)

The marker discipline is a human-operator habit: read each response, decide
whether anything out-of-scope deserves logging, ack via the marker.
Dispatched / headless sessions have no addressee for that discipline — the
model can't satisfy a requirement it has no context for, and `stop_hook_active`
only breaks immediate same-turn retry loops, not multi-turn confusion spirals.

You don't need to set anything to opt into this — the hook just notices when
`CLAUDE_CODE_ENTRYPOINT != "cli"` and exits 0 silently. If you need the
discipline-enforcement to fire in a headless context anyway, the existing
`FOUND_ISSUES_STOP_REMINDER` knob still wins: when it's unset/`on`, the
entrypoint check runs; if you ever wanted to *force* enforcement in headless
mode, that would require unsetting `CLAUDE_CODE_ENTRYPOINT` upstream of the
hook (not recommended — Claude Code uses it internally too).

## Defer-flow tunables

The defer-recurrence flow (v1.0.5+) ships with conservative defaults.
Override either knob to match your team's tolerance for nudge cadence.

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_DEFER_TOUCH_THRESHOLD` | `3` | Base threshold for cycle 1. The first nudge fires when a `[deferred]` entry has been touched this many times. |
| `FOUND_ISSUES_DEFER_ESCALATION_FACTOR` | `2` | Multiplicative factor for subsequent cycles. Cycle N's threshold is `base × factor^(N-1)`. With defaults: cycle 1 = 3, cycle 2 = 6, cycle 3 = 12, cycle 4 = 24. |

Examples:

```bash
# More patient: nudge after 5 touches (cycle 1), 25 (cycle 2), 125 (cycle 3)
export FOUND_ISSUES_DEFER_TOUCH_THRESHOLD=5
export FOUND_ISSUES_DEFER_ESCALATION_FACTOR=5

# More aggressive: nudge on every other touch, no escalation
export FOUND_ISSUES_DEFER_TOUCH_THRESHOLD=2
export FOUND_ISSUES_DEFER_ESCALATION_FACTOR=1
```

Invalid values (non-numeric, ≤ 0) warn to stderr and fall back to the
defaults. The warning fires once per `found-issues log` invocation that
touches a deferred entry, not on shell startup.

## Status-segment tunables

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_STALE_DAYS` | `30` | The "stale" counter in `found-issues status` flags `[open]` entries older than this many days. Drop it to surface bit-rot sooner; raise it for projects that genuinely revisit entries quarterly. |
| `FOUND_ISSUES_SEGMENT_AUTOSYNC_INTERVAL` | `600` | Seconds between background syncs fired from the statusline-segment renderer. Lower for fresher counts at the cost of more `gh pr view` calls; raise for long sessions where you don't need second-by-second accuracy. Has no effect when `FOUND_ISSUES_SEGMENT_AUTOSYNC=off`. |
| `FOUND_ISSUES_SEGMENT_CACHE` | `on` | Builtin-only cache for `status --format=segment` (statusline renders). A render whose ledger bytes, CLI version, `FOUND_ISSUES_STALE_DAYS`, locale and date all match the cached render prints the cached segment without starting a single process; anything else runs the full count. Lives under `~/.cache/found-issues/segment/` (or `$FOUND_ISSUES_CACHE_DIR/segment/`). Needs bash 4.2+; older bash always takes the full path. Set to `off` to always count. |

```bash
# Surface stale entries after a week instead of a month
export FOUND_ISSUES_STALE_DAYS=7

# Tighter segment-autosync — refresh every 2 minutes instead of 10
export FOUND_ISSUES_SEGMENT_AUTOSYNC_INTERVAL=120
```

## Harness detection & Codex hooks

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_HARNESS` | (auto-detected) | Forces which harness a hook or the CLI thinks it's running under: `claude`, `codex` or `agy`. Takes priority over the `CLAUDE_CODE_ENTRYPOINT` / `PLUGIN_DATA` auto-detection in `lib/harness.sh:fi_detect_harness`. This is what `found-issues install-codex-hooks` sets on every command it writes into `hooks.json` (`env FOUND_ISSUES_HARNESS=codex ...`) — Codex 0.144.5 hooks run outside the plugin manifest, so they never receive `PLUGIN_DATA` on their own. Also useful for testing either code path deterministically. |
| `FOUND_ISSUES_CODEX_HOME` | `$HOME/.codex` | Overrides where `found-issues install-codex-hooks` / `uninstall-codex-hooks` read and write `hooks.json`. The `--codex-home <path>` flag on either subcommand wins over this. |

Codex CLI 0.144.5 removed the `plugin_hooks` feature, so a plugin's own
`hooks.json` manifest pointer never loads on Codex — run `found-issues
install-codex-hooks` once after `codex plugin add` to wire hooks into
`$CODEX_HOME/hooks.json`. Since 2.10.3 the shims pick the newest installed
version at run time. Routine plugin updates need no reinstall. Run
`found-issues doctor` to check for new or untrusted hooks. See
[`AGENTS.md`](../AGENTS.md#installing-for-codex).

## Mode override

The plugin auto-detects which mode each repo is in (`local` / `git` /
`github-direct` / `github-pr`). The detection is cached per-repo for 1
hour at `~/.cache/found-issues/mode_<owner>_<repo>`.

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_MODE` | (auto-detected) | Forces a specific mode for the current invocation. Useful for testing or for repos where auto-detection gets it wrong. Any non-empty value short-circuits detection (the value is used verbatim — valid values are `local`, `git`, `github-direct`, `github-pr`). |

```bash
# Force github-pr mode for a repo whose detection lands on github-direct
export FOUND_ISSUES_MODE=github-pr
```

## Internal / testing knobs

These exist for testing and edge cases. Most users never touch them.

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_BIN` | (resolved via `command -v`) | Path to the `found-issues` CLI. Hooks use this to invoke the CLI when it's not on PATH. Set explicitly when running tests against an unpacked build. |
| `FOUND_ISSUES_LIB_DIR` | (resolved relative to `$FOUND_ISSUES_BIN`) | Path to the `lib/` directory. Hooks source `parse-entries.sh`, `canonicalize.sh`, and `detect-mode.sh` from here. Override when running tests outside the installed-plugin layout. |
| `CLAUDE_PROJECT_DIR` | (set by Claude Code) | Used as the search root by `found-issues status` when invoked from a statusline subprocess (which doesn't inherit the workspace as cwd). Falls back to `$PWD`. The `--cwd PATH` flag overrides this. |
| `CLAUDE_PLUGIN_ROOT` | (set by Claude Code) | Used by hooks to locate the plugin's `lib/` when `FOUND_ISSUES_LIB_DIR` isn't set. |
| `FOUND_ISSUES_AUTOSYNC_CMD` | (none) | Overrides the command dispatched by the segment-autosync and `post-bash-dispatch.sh` hooks. Tests set this to a marker-writer so they can verify dispatch without invoking real `gh pr view` traffic. Production users have no reason to set it. |
| `FOUND_ISSUES_CACHE_DIR` | `$HOME/.cache/found-issues` | Override the cache root that holds segment-autosync's timestamp file (`segment-autosync-ts`) and other plugin caches. Tests use this for isolation. |
| `FOUND_ISSUES_BASH` | (resolved via `PATH`) | Path to the `bash` binary used by the Python statusline shim on Windows, where PATH resolution can land on the WSL `bash` instead of Git Bash. Set it to Git Bash's `bash.exe` if the Python custom-target segment renders empty on Windows. |
| `FOUND_ISSUES_DEBUG_BIN` | (unset) | Any non-empty value makes the SessionStart hook print the CLI it resolved (`found-issues: hook resolved FI_BIN=...`) to stderr. Diagnostic only — never changes which binary is chosen; `FOUND_ISSUES_BIN` is the actual override. Added in v2.2.2 because the choice is invisible otherwise and the answer surprises people: a `found-issues` on `PATH` (the **installed** plugin) outranks the co-located `FI_BIN_DIR` binary, so running the hook from a source checkout silently exercises the installed version and a local change looks like it had no effect. Claude Code injects a version-pinned plugin bin dir at session start, so a session started before a release keeps resolving the OLD version until it restarts — including that session's auto-sync. |

## Discoverability

The plugin tries to surface friction in-band rather than expecting users
to find this page:

- The Stop hook shows nothing by default (3.10.0); its opt-in block mode
  (`FOUND_ISSUES_STOP_REMINDER=block`) prints the markers to copy.
- `pre-branch-delete` prints the promote sequence when it blocks. It
  deliberately does NOT name `FOUND_ISSUES_PROMOTE_GUARD=off`: the agent
  reads that message, and an advertised off switch is the cheapest way past
  the guard (v2.9.3). The switch is documented here for operators.
- Invalid defer-flow tunables warn to stderr with the variable name.

If a hook is misbehaving and there's no helpful message, that's a bug —
open an issue.

## Read-only clones (v3.11.0)

A clone that only ever pulls (a deploy box, a consumer machine) must not get
an uncommitted ledger edit: git refuses the next `git pull --ff-only` even
when upstream committed the byte-identical change. Mark such a clone
read-only and every sync there (SessionStart, statusline autosync, the
post-merge hook and an explicit `found-issues sync`) reports what it would
close, demote or archive, and writes nothing:

```bash
git config found-issues.readonly true    # this clone only
```

`FOUND_ISSUES_READONLY=1` does the same from the environment, and
`FOUND_ISSUES_READONLY=0` turns it off for one command whatever git config
says (the env var, when set, wins). Reads, counts and the SessionStart entry
list are unchanged. `found-issues doctor` shows the setting under Hook
opt-outs. Other commands (`log`, `resolve`, `archive`) still write: they
only run when someone asks for them.

## Auto-fix settings (v3)

Auto-fix is configured in git config, not env vars: `--global` sets the
default, a repo's local value overrides it. `found-issues config` lists,
gets, sets and unsets them with validation:

```bash
found-issues config                          # every setting, its value and source
found-issues config autofix true             # this repo (prints the auto-merge disclosure)
found-issues config autofix.dailyFixes 3 --global
found-issues config autofix.sweepBatch --unset
```

| Key (`found-issues.…`) | Default | What it controls |
|---|---|---|
| `autofix` | `false` | Turns auto-fix on. Fix PRs merge themselves and runs bill your account. |
| `autofix.engine` | `auto` | `claude`, `codex`, `agy` (Gemini via Antigravity CLI) or `auto` (the session's own harness) |
| `autofix.agyModel` | `gemini-4-neon-medium` | Gemini fixer and classifier ID from `agy models` |
| `autofix.agyVerifierModel` | `gemini-4-carbon-high` | Gemini reviewer ID from `agy models` |
| `autofix.agyRunTokens` | unset | Spot token cap, checked before each call. The last call can exceed the cap. |
| `autofix.agySweepTokens` | unset | Sweep token cap across all batches, including classification |
| `autofix.codexModel` | `gpt-6.1-sol` | Codex fixer (effort medium) and classifier (effort low) model, or `inherit` for `~/.codex/config.toml` |
| `autofix.codexVerifierModel` | `gpt-6-astra` | Codex verifier model (effort high), or `inherit` |
| `autofix.codexRunTokens` | unset (no cap) | Codex tokens per spot run, e.g. `800000` (about 3x a measured spot run); checked before each child, so one child can overshoot |
| `autofix.codexSweepTokens` | unset (no cap) | Codex tokens per sweep (all batches), e.g. `2400000` |
| `autofix.testCommand` | detected | The command that proves a fix. Detected: every suite found, joined with `&&` — bats, Node (installed with its lockfile's tool first), pytest (through `uv run` in a uv project), go, cargo, Gradle, Maven; `make test` only when nothing else is found. No command found = nothing is queued. Set it for a suite in a subfolder or one that needs setup. It runs on the PATH of the session that triggered the fix, not the repo's toolchain pin: in a repo pinned with mise or asdf (`.mise.toml`, `.tool-versions`), wrap it, e.g. `mise exec -- bash -c 'npm ci && npm test'`; `doctor` warns when a pinned repo's command is not wrapped |
| `autofix.sweepTestCommand` | off | Optional focused command for each sweep entry's test and verification. Set it directly in git config, e.g. `found-issues config autofix.sweepTestCommand 'bats tests/smoke.bats'`. Set the full `autofix.testCommand` directly too, or let found-issues detect it. Each batch runs the full suite on the clean baseline and on the approved batch before opening a PR. An active focused sweep refuses changed test commands. Spot fixes use their usual full suite. |
| `autofix.fixerTestCommand` | unset | (3.14.0) The command the headless fixer itself may run, exactly or with arguments appended (meant for a test file), in place of the test command. Set it when the test command cannot work inside the fixer's sandbox, which holds no SSH key and can write only to the worktree and the package caches: for example a test command that sends the suite to another machine, with `bats` as the fixer's command. The fixer then never runs the test command; bash still proves every fix with it afterwards, outside the sandbox, and sends the fixer the output of a failed run. **Name a test runner, never a shell or an interpreter** (`bash`, `sh`, `env`, `make`, `npx`, `uv run`, `python`): the fixer may append any arguments, so such a value lets it run anything, limited only by the sandbox, and on a host with no sandbox runtime by nothing. Read once per fix, before the fixer starts. `autofix ready` shows it |
| `autofix.worktreeFiles` | unset | Gitignored files your tests need (e.g. `tools/config.local.toml`), repo-relative, separated by spaces and/or commas. Auto-fix copies each into every fix worktree before the base test run, from the checkout it runs in or, for a linked worktree, from the main worktree. Only a path the repo ignores is copied, so it can never land in a fix commit; names with spaces are not supported |
| `autofix.dailyFixes` | `5` | Spot fixes per repo per day. A cached failure or an issue closed while waiting for tests costs no slot. A failed baseline is cached for up to 24 hours per branch, commit and test command |
| `autofix.dailySweeps` | `1` | Sweeps per repo per day, independent of the spot limit. A classifier call counts even if its response is unusable or yields no fixes. |
| `autofix.sweepThreshold` | `5` | Fixable entries that trigger a sweep (`/found-issues:setup` offers 5, 10, 20 or any whole number) |
| `autofix.sweepBatch` | `8` | Fixes per sweep PR; a sweep fixes every fixable entry, one PR per batch (a legacy `sweepMax` is read when this is unset: the listing then shows `<n> (from legacy sweepMax)`, `found-issues config autofix.sweepMax --unset [--global]` removes it, and setting it is refused in favour of this key) |
| `autofix.runBudget` | unset (no cap) | USD estimate per spot run (Claude Code's `total_cost_usd`) |
| `autofix.sweepBudget` | unset (no cap) | USD estimate per sweep, shared by all of its batches |
| `autofix.runTimeoutMin` | `20` | Minutes per engine call or test run, as a floor (since 3.9.0): every base test run records its time (`found-issues autofix ready` shows it), and the limit becomes twice a measured passing suite, or twice the limit a timed-out one hit, up to 120 min. A value above 120 is used as is |
| `autofix.testSlot` | `true` | (3.13.0) One auto-fix test run at a time per machine, across every repo and every found-issues process of your user: base tests, the fix loop, `autofix test`/`verify`/`ship`, `fix test`/`fix ship` and the `merge-when-green` rebuild all take the same slot (`~/.claude/found-issues/autofix/test-slot`). A wait does not count against `runTimeoutMin`, shows in the item log and `autofix status`, and is bounded: past `FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS` the run goes ahead without the slot and says so. A slot whose holder died is taken over. `false` runs this repo's tests without it. Not covered: tests a headless fixer runs itself (they only get the lower priority) and tests your own git hooks run on commit or push |
| `autofix.niceness` | `10` | (3.13.0) CPU niceness for everything auto-fix launches: test commands and the headless fixer, verifier and classifier. `0` turns it off, up to `19`. Skipped where `nice` is missing |

| Variable | Default | What it controls |
|---|---|---|
| `FOUND_ISSUES_AUTOFIX` | (unset) | `off` stops auto-fix in this shell, whatever git config says |
| `FOUND_ISSUES_AUTOFIX_LAUNCHER` | (auto) | `headless` forces launcher A (a detached `autofix run`) even in auto/bypass sessions |
| `FOUND_ISSUES_AUTOFIX_STOP_GRACE` | `60` | Seconds an in-session item has to be claimed before the Stop hook launches it headlessly |
| `FOUND_ISSUES_AUTOFIX_LOCK_STALE` | `3600` | Seconds after which a repo's run lock counts as abandoned |
| `FOUND_ISSUES_AUTOFIX_SHIP_TRIES` | `3` | Ship attempts a sweep gets. A failed ship keeps the sweep's branch and requeues it so the next run only ships; the last failure ends the sweep failed, its branch still kept |
| `FOUND_ISSUES_AUTOFIX_SHIP_WAIT` | `900` | Seconds before a requeued sweep retries its ship |
| `FOUND_ISSUES_AUTOFIX_OUTAGE_MAX` | `3` | Engine outages in a row (a failed turn, a verifier that died) after which a spot item finishes failed with the last outage text instead of being requeued again |
| `FOUND_ISSUES_AUTOFIX_TIMEOUT_SECS` | measured (see `runTimeoutMin`) | Per engine-call timeout override; pins the limit, so a suite that timed out at it is not queued again until it changes |
| `FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS` | `7200` or `300` | Longest wait for the machine's test slot before a run goes ahead without it. Unset: `7200` (the longest run limit a holder gets) for a background run, and `300` for a call made inside a Claude Code or Codex tool call (an in-session fixer, `fix test`), which that tool kills after 10 minutes |
| `FOUND_ISSUES_FIX_SHIP_TIMEOUT_SECS` | `3600` | Test-gate timeout for `found-issues fix ship` (independent of `runTimeoutMin`); on failure ship prints the failing-tests report |
| `FOUND_ISSUES_AUTOFIX_MERGE_POLLS` / `_MERGE_SLEEP` | `180` / `60` | How long `autofix merge-when-green` waits for checks (180 looks 60 s apart = three hours; without `--auto` a repo with a slow suite depends on this window). It merges only a head that reads green on two looks in a row with no workflow run for it queued or running, pinned with `--match-head-commit`; an empty check list counts as green only in a repo with no workflow files and no check suite that has check runs for the head (a placeholder suite with no runs, such as the one a Cloudflare app leaves on every commit, does not count), and a merge needs the head sha. A PR that conflicts with its base only in the ledger gets the base merged in (both sides' annotations kept, at most 3 times) and is waited on again; a conflict anywhere else stops the watch. A PR an older version armed with `--auto` has a `--guard` watcher: it turns that auto-merge off before its first look and then carries on exactly like the plain watcher (nothing arms `--auto` again; `found-issues autofix disarm-auto [--apply]` lists the ones still armed; `--apply` turns auto-merge off and starts a watcher for each). One watcher per PR, plain or `--guard`: a second exits at once. A refused merge because the head or base moved, or the base branch's policy or required checks are not met yet, starts over and keeps waiting until the poll limit; when a watcher gives up for good, why is shown by `found-issues autofix status` ("merge watcher stopped") |
| `FOUND_ISSUES_AUTOFIX_RERUN_CHECKS` | on | When a fix PR's checks read red twice in a row and none of its runs is still going, `autofix merge-when-green`  re-runs the failed jobs of that commit's newest run per workflow once and keeps waiting; a second failure on the same commit stops the watch. `off` stops at the first failure |
| `FOUND_ISSUES_AUTOFIX_RERUN_SETTLE` | `120` | Seconds after such a re-run during which a red read is taken as GitHub's old result, not a second failure |
| `FOUND_ISSUES_AUTOFIX_WAIT_RECHECK` | `900` | Seconds before a waiting item (its cited file is not on the landing branch yet, or has uncommitted or unpushed changes) is looked at again |
| `FOUND_ISSUES_AUTOFIX_WAIT_MAX` | `259200` | Seconds (3 days) a spot item may wait before it retires stale |
| `FOUND_ISSUES_STATE_DIR` | `~/.claude/found-issues` | Where the queue, locks, caps and the statusline's run counts live |

Set by the plugin, not by you: `FOUND_ISSUES_AUTOFIX_CHILD=1` marks a
headless fixer, which queues what it logs but launches nothing.

The kill switch for every repo at once is `found-issues autofix off`
(undo: `found-issues autofix on`); `found-issues autofix cancel <id>`
stops one queued or running fix.

## Where to set these

| Where | Scope |
|---|---|
| Inline (`FOO=bar found-issues …`) | One command only |
| `~/.zshrc` / `~/.bashrc` | Every shell on this machine |
| `~/.config/claude-code/env` (if your CC install reads it) | Claude Code sessions only |
| Project-local `.envrc` (with [direnv](https://direnv.net/)) | One repo only |

The plugin reads them at invocation time — no restart needed beyond
opening a new shell after editing your rc file.
