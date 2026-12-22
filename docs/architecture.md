# Architecture

How the pieces fit together.

## Component map

```
                    ┌─────────────────────────────────┐
                    │       Claude Code session        │
                    │                                  │
                    │  Rules (SessionStart-injected):  │
                    │  • skills/rules/SKILL.md         │ ◀── rules guide
                    │                                  │     Claude's behavior
                    │  Slash commands:                 │     proactively
                    │  • /found-issues:log             │
                    │  • /found-issues:sync            │
                    │  • /found-issues:annotate-pr     │ ◀── user-invocable +
                    │  • /found-issues:annotate-commit │     agent-invocable
                    │  • /found-issues:promote         │
                    │  • /found-issues:status          │
                    │  • /found-issues:fix, :decide,   │
                    │    :defer, :archive, :setup ...  │
                    │                                  │
                    │  Plugin agents (auto-fix, B):    │
                    │  • found-issues-fixer            │
                    │  • found-issues-sweeper          │
                    │                                  │
                    │  Hooks (auto-fire):              │
                    │  • SessionStart  ──────► sync    │
                    │  • Stop  ─────────► force marker │
                    │  • PreToolUse(Write/Edit)        │
                    │      └► format-enforcer          │
                    │  • PreToolUse(Bash)              │
                    │      └► pre-branch-delete        │
                    │  • PostToolUse(Bash)             │
                    │      └► post-bash-dispatch       │
                    │  • PostToolUse(Read/Edit/Write)  │
                    │      └► first-touch              │
                    │  • UserPromptSubmit              │
                    │      └► prompt-nudge             │
                    └────────────────┬─────────────────┘
                                     │
                                     │ shell out
                                     ▼
                    ┌─────────────────────────────────┐
                    │     bin/found-issues (CLI)       │
                    │                                  │
                    │  Subcommands:                    │
                    │  • log   ─── append entry        │
                    │  • sync  ─── annotation/tomb     │
                    │  • status ── counters            │
                    │  • annotate-pr/commit            │
                    │  • promote, resolve, tag, decide │
                    │  • autofix … (queue → worktree → │
                    │    fixer → verifier → PR → merge)│
                    └────────────────┬─────────────────┘
                                     │
                                     │ source
                                     ▼
                    ┌─────────────────────────────────┐
                    │            lib/                  │
                    │                                  │
                    │  • canonicalize.sh — paths,      │
                    │    symptoms, dedup keys          │
                    │  • parse-entries.sh — read +     │
                    │    parse + count entries         │
                    │  • detect-mode.sh — mode         │
                    │    auto-detection (1h cache)     │
                    │  • hook-gate.sh — zero-fork      │
                    │    relevance gates (Bash hooks)  │
                    │  • segment-cache.sh — builtin    │
                    │    statusline fast path          │
                    │  • one module per subcommand     │
                    │    family — log.sh, defer.sh,    │
                    │    resolve.sh, list-status.sh,   │
                    │    doctor.sh, statusline-*.sh,   │
                    │    annotate*.sh, sync.sh,        │
                    │    promote.sh — the §12 split,   │
                    │    complete as of v2.2.9         │
                    │  • autofix-*.sh — the v3 auto-fix│
                    │    pipeline (14 modules)         │
                    └────────────────┬─────────────────┘
                                     │
                                     │ reads/writes
                                     ▼
                    ┌─────────────────────────────────┐
                    │     <repo>/docs/found-issues.md  │
                    │     (or <cwd>/.found-issues.md   │
                    │      in local mode)              │
                    │                                  │
                    │  - [open] [!] 2026-05-08 ...     │
                    │  - [open] 2026-05-08 ... (PR:..)│
                    │  - [fixed] 2026-05-08 ... (..)   │
                    └─────────────────────────────────┘
```

## Layer responsibilities

### Rules (injected by SessionStart)

`hooks/session-start.sh` injects the agent rules into every new session —
plain stdout on Claude Code, the `additionalContext` JSON envelope on Codex.
This is what makes the agent *proactively* log issues. Which text it injects
depends on `FOUND_ISSUES_SESSION_CONTEXT` (3.4.0):

- `standard` (the default): the complete rules text from `lib/rules-full.md`
  (minus its loc-override comment) plus the lean entry block (status line,
  critical entries, up to 3 entries no file hook can surface, one pointer).
- `lean` (opt-in): only the ~1 KB core, which is the body of
  `skills/rules/SKILL.md` (frontmatter stripped), plus the same lean entry block.
- `full` (rollback): `lib/rules-full.md` verbatim plus the 3.3.1 `[open]` list.

A resumed session (`source: resume`) gets none of this, because its transcript
already holds the context from its first start; the hook's mechanical work
(sync, onboarding marker, auto-fix summary) still runs.
Until 2.10.x the Claude side relied on the skill being auto-loaded, but
its `disable-model-invocation: true` does the opposite — it keeps a skill
out of the model's context unless the user types its slash command — so
the rules never reached Claude sessions (2026-10-03 audit, prompt-17).
The skill stays as the single source and a user-invocable reference.

The rules answer: when to log, when not to log, when to annotate, when
to promote, what the format is.

### Slash commands (user/agent surface)

Markdown files in `commands/` invoked as `/found-issues:<name>` (14 of
them: `log`, `sync`, `status`, `annotate-pr`, `annotate-commit`, `promote`,
`promote-deferred`, `defer`, `decide`, `archive`, `fix`, `doctor`, `setup`,
`uninstall`). Each is
a thin instruction file that tells Claude what to do — most just delegate
to the CLI. Two exceptions carry real procedure: `/found-issues:sync`
(Claude reads code and verifies unannotated entries) and
`/found-issues:fix` (verify → triage → gate → fix → ship over the open
entries, consuming `list --json`).

### Hooks (enforcement layer)

Bash scripts in `hooks/`, registered via `hooks/hooks.json` on Claude
Code (the plugin manifest) or via `found-issues install-codex-hooks`
into `$CODEX_HOME/hooks.json` on Codex — see Harness adapters below for
why registration differs by harness. They turn the CLAUDE.md rules into
mechanical behavior. Seven lifecycle hooks plus one optional per-repo git
hook:

| Hook | Event | Job |
|---|---|---|
| `session-start.sh` | SessionStart | Run sync silently, inject the full rules and a lean ledger summary (criticals, up to 3 entries for files not in the repo, a pointer line; fenced as untrusted data) into a new session's context. With no open entries only the rules print. `FOUND_ISSUES_SESSION_CONTEXT=lean` swaps the rules for a ~1 KB core; `full` restores the 3.3.1 `[open]` list. A resumed session gets no injection. Auto-migrate broken custom statusline targets |
| `stop-reminder.sh` | Stop | After a turn with substantive tool use (Edit/Write/MultiEdit/mutating Bash), queue one silent reminder per session that `prompt-nudge.sh` hands the model with the next prompt (default since 3.10.0); `FOUND_ISSUES_STOP_REMINDER=block` instead blocks once per session in sessions that edited code and asks for the `<!-- found-issues-checked: ... -->` marker; pure-conversation turns and non-interactive (`CLAUDE_CODE_ENTRYPOINT != cli`) sessions pass through |
| `prompt-nudge.sh` | UserPromptSubmit | Hand a pending stop-reminder reminder to the model with the next prompt, once (no extra turn) |
| `format-enforcer.sh` | PreToolUse Write/Edit | Block malformed entries before they land |
| `pre-branch-delete.sh` | PreToolUse Bash | Block branch deletion if entries unpromoted |
| `post-bash-dispatch.sh` | PostToolUse Bash | Auto-annotate PR/commit entries matching just-changed lines (`--hook-auto`), surfacing only judgment cases; background `sync` after `gh pr merge`/`close`/`reopen` |
| `first-touch.sh` | PostToolUse Read/Edit/Write/MultiEdit (Codex: `apply_patch`) | The first time a session touches a file, show that file's `[open]` entries (up to 5, then a `found-issues list --path` pointer), once per file per session |
| `pre-commit.sh` | git pre-commit (per-repo, opt-in) | Format check at commit time |

Hooks fail open — if anything goes wrong, they exit 0 silently rather
than break the session.

### Harness adapters

One CLI, one `lib/`, one ledger — two thin adapters translate the same
core into each harness's own UI conventions:

- **Claude Code adapter** — `commands/*.md` slash commands
  (`/found-issues:<name>`) plus the SessionStart rules injection described
  above (the complete rules from `lib/rules-full.md` by default; only the
  `skills/rules/SKILL.md` core in `lean` mode).
- **Codex adapter** — `codex-skills/fi-<name>/SKILL.md`, generated from
  `commands/*.md` by `scripts/gen-codex-skills.sh` (invoked as `$fi-<name>`
  mentions or by description match), plus the same SessionStart rules
  injection: `hooks/session-start.sh` builds the same text for the active
  `FOUND_ISSUES_SESSION_CONTEXT` mode (the complete rules by default, the
  core in `lean`), rewrites the Claude-only `/found-issues:` syntax to `$fi-`
  mentions, and emits it together with the ledger block as one JSON envelope
  (see below).

The hook *scripts* themselves are shared, not adapted — every script in
`hooks/` runs unmodified on both harnesses; the same JSON payload shape
arrives on stdin either way. Registration differs, though: on Claude
Code, `hooks/hooks.json` (the plugin manifest) auto-wires them at
install time. On Codex the plugin registers none. Codex CLI 0.144.5
stopped loading a plugin's hooks and 0.179.0 loads them again, but that
file names Claude Code's tools and Codex voids trust in a plugin's hooks
at every update. So `.codex-plugin/plugin.json` points at
`hooks/codex.json`, which is empty. Without the key Codex would find
`hooks/hooks.json` by itself and run every hook twice. The same scripts
are registered a different way: `found-issues install-codex-hooks` writes
nine hook entries (SessionStart, the format enforcer, the branch-delete
guard, the PostToolUse annotator for Bash and T3 Code's pull-request
tools, first-touch, the Stop nudge and the prompt reminder) into Codex's
own stable user-level `$CODEX_HOME/hooks.json`, each command prefixed with
`env FOUND_ISSUES_HARNESS=codex` so the script self-identifies without
needing `PLUGIN_DATA` (which a hook run outside the plugin manifest
never receives). Since 2.10.3 each entry runs a stable shim under
`$CODEX_HOME/found-issues/hooks/` that picks the newest found-issues in
Codex's plugin cache at run time, so the entries stay byte-identical
across `codex plugin` updates and need no re-run or new `/hooks` review.
The installer is idempotent: it strips and reinstalls its own entries.

`lib/harness.sh` is the one harness-detection point: `fi_detect_harness`
honors `FOUND_ISSUES_HARNESS` first, then falls back to
`CLAUDE_CODE_ENTRYPOINT` (Claude) vs `PLUGIN_DATA` (Codex). Two emit
helpers format hook output for whichever harness is running — plain text
on Claude either way; on Codex, `fi_emit_post_context` nests
`additionalContext` under `hookSpecificOutput` with
`hookEventName: "PostToolUse"`, and `fi_emit_session_context` does the
same for SessionStart with `hookEventName: "SessionStart"` (both mirror
Codex's `*.command.output` JSON Schema — flat top-level fields are
dropped, not extra data). Both adapters read and write the same
committed `docs/found-issues.md` — a repo worked on from both harnesses
shares one ledger with no migration step.

### CLI (`bin/found-issues`)

Single bash script with subcommands. Sourced by hooks; directly
invocable from any shell once the plugin is installed (plugin spec
auto-adds `bin/` to PATH).

Subcommands:

| Subcommand | Job |
|---|---|
| `log` | Append a new `[open]` entry with dedup |
| `sync` | Annotation-driven flips + tombstone close (no AI — that's the slash command's job) |
| `status` | Print counters in segment / plain / json format |
| `list [--status=...] [--json]` | Conflict-aware entry listing (default: open); `--json` emits structured entries feeding `/found-issues:fix` |
| `annotate-pr <N> [--pick <loc>,...] [--all]` | Append `(PR: org/repo#N)` to matching entries; ambiguous file-level matches require explicit selection |
| `annotate-commit [<sha>]` | Append `(commit: <sha>)` to matching entries |
| `resolve <match> [--verified ai\|review\|human]` | Flip `[open]` to `[fixed]` with `(verified: …) (fixed: <date>)`; the only supported close besides sync |
| `unannotate <match> <ref>` | Strip one `(PR:)`/`(PR-auto:)`/`(commit:)`/`(commit-auto:)` marker, to undo a mis-annotation |
| `tag <match> --fix S\|M\|L \| --decide … \| --manual … \| --hold …` | Set an entry's one v3 fix tag (off-limits paths are forced to `manual`) |
| `decide [--count] \| decide <match> --answer …` | The v3 decision queue: list `(decide: …)` entries, record the answer |
| `config [<key> [<value>\|--unset]] [--global]` | Read and write `found-issues.*` git config settings |
| `autofix …` | The v3 auto-fix family: `on`/`off`, `status`, `summary`, `ready`, `cancel`, `run`, the launcher-B steps (`claim`, `brief`, `next`, `search`, `test`, `verify`, `diff`, `ship`, `release`) and `merge-when-green` (see Auto-fix below) |
| `fix workspace\|test\|ship` | Plumbing for the interactive `/found-issues:fix` command, on the auto-fix worktree and ship code |
| `promote` | List branch-only `[open]` entries needing consolidation |
| `archive` | Move old `[fixed]` entries to `docs/found-issues-archive.md` |
| `defer` / `promote-deferred` | Flip `[open]` ⇄ `[deferred]` with touch/cycle bookkeeping |
| `install-statusline` / `uninstall-statusline` | Install or remove the statusline counter segment (canonical or `--target` custom shims) |
| `doctor` / `doctor-statusline` / `doctor-statusline-runtime` | Health checks: general, statusline integration, runtime probe |
| `install-fi-alias` / `uninstall-fi-alias` | Manage the personal `/fi` shortcut |
| `install-codex-hooks` / `uninstall-codex-hooks [--codex-home PATH]` | Merge/remove found-issues' own hook entries in Codex's user-level `$CODEX_HOME/hooks.json` (see Harness adapters below) |
| `uninstall` | Wipe plugin-private state before `/plugin uninstall` |

### lib (shared bash)

Function libraries sourced by the CLI and (some) hooks. Each file's
header lists its functions.

| File | Job |
|---|---|
| `canonicalize.sh` | path/symptom normalization, dedup key generation |
| `parse-entries.sh` | find the ledger, parse one line, filter by status, count by category |
| `detect-mode.sh` | auto-detect mode (`local`/`git`/`github-direct`/`github-pr`) with 1h cache |
| `repo-id.sh` | the origin `org/repo` slug, shared by the CLI and `post-bash-dispatch.sh` |
| `harness.sh` | which harness runs a hook, and how to emit its context |
| `hook-gate.sh` | zero-fork relevance gates for the Bash-matcher hooks |
| `session-context.sh` | entry selectors for the lean SessionStart block and first-touch |
| `segment-cache.sh` | builtin-only cache for `status --format=segment` |
| `rules-full.md` | the complete agent rules SessionStart injects by default |
| `log.sh`, `resolve.sh`, `defer.sh`, `promote-deferred.sh`, `promote.sh`, `archive.sh`, `tag.sh`, `decide.sh`, `unannotate.sh`, `list-status.sh`, `sync.sh` | one module per ledger subcommand |
| `annotate.sh`, `annotate-commands.sh` | the shared annotate engine, and the `annotate-pr`/`annotate-commit` subcommands |
| `statusline-core.sh`, `statusline-install.sh`, `statusline-target.sh`, `statusline-uninstall.sh` | the statusline segment: state detection, install (canonical and `--target` bash/node/python), uninstall |
| `doctor.sh`, `help.sh`, `fi-alias.sh`, `codex-hooks.sh`, `codex-rewrite.sh`, `uninstall.sh` | health report, help text, the `/fi` alias, Codex hook wiring and text rewrites, cleanup |
| `fix-plumbing.sh` | `found-issues fix workspace\|test\|ship` for `/found-issues:fix` |
| `autofix.sh` | the `autofix` subcommand dispatcher |
| `autofix-config.sh` | settings, kill switch, state paths, test command, engine |
| `autofix-tags.sh`, `autofix-classify.sh` | fix tags and off-limits paths; the sweep's read-only classify pass |
| `autofix-queue.sh` | items, repo lock, caps, crash reaping, landing branch, worktree, base tests, claim and release |
| `autofix-ready.sh` | per-repo readiness: measured base suite, sized watchdog, queue gate |
| `autofix-hook.sh` | hook-side launcher choice (A headless or B in-session) and the Stop fallback |
| `autofix-engine.sh` | launcher A's headless fixer and verifier children (`claude -p` / `codex exec`) under a watchdog |
| `autofix-slot.sh` | the machine-wide test slot (one auto-fix test run at a time, dead holders taken over, bounded wait) and the `nice` prefix |
| `autofix-b.sh` | the launcher-B CLI steps the in-session fixer agent calls |
| `autofix-sweep.sh` | auto-sweep: candidates, claim, per-entry commits, batches, one PR |
| `autofix-ship.sh` | tests, commit, push, PR, annotation, auto-merge, and `merge-when-green` (ledger-conflict resolution, squash-retarget rebuild, one re-run of failed checks) |
| `autofix-status.sh` | `status`, `cancel`, the statusline state, the SessionStart summary, the doctor section |

### Auto-fix (v3)

Opt-in (`found-issues autofix on`, per repo or `--global`). Spec:
`docs/superpowers/specs/2026-10-03-autofix-v3-design.md`.

1. **Queue** — `log` of a `(fix: small)` entry (or `tag --fix`) writes a
   key=value item to `~/.claude/found-issues/autofix/<repo>/queue/<id>` and
   prints `AUTOFIX-QUEUED <id>`; enough fixable entries queue a sweep
   (`AUTOFIX-SWEEP-DUE`). A directory move (`queue` → `running` → `done`)
   is each state change.
2. **Launch** — `post-bash-dispatch.sh` sees the marker and picks a
   launcher: **B** (Claude Code in auto or bypass mode) asks the main agent
   to start the `found-issues-fixer` / `-sweeper` plugin agent in the
   background; **A** (any other mode, and Codex) starts a detached
   `found-issues autofix run <id>`. The Stop hook catches items no launcher
   took.
3. **Claim** — repo lock, daily caps, readiness gate, a landing branch (the
   branch the entry was logged on, or the default branch when that branch
   changes only the ledger), a worktree under `.claude/worktrees/fi-*`, and
   one base test run (a red base retires the item; a flaky one is noted).
4. **Fix and verify** — the fixer (headless child for A, the plugin agent
   for B) only edits files in the worktree; bash runs the tests, then a
   read-only verifier that approves or rejects the diff, and records the
   approved tree.
5. **Ship** — bash commits, pushes, opens the PR into the landing branch,
   annotates the entry on the PR branch and in the source ledger, and spawns
   `merge-when-green`. It never arms GitHub's `--auto`: that waits only for
   required checks and merges at once when none are pending that way.
6. **Merge** — a `merge-when-green` watcher merges once the head's checks
   read green on two looks in a row with no run still going (pinned to that
   head with `--match-head-commit`), resolves ledger-only
   conflicts by merging the base in, and rebuilds the PR on the default
   branch when GitHub retargeted it after its landing branch was
   squash-merged. Anything else that conflicts stops for a person. Run
   logs: `~/.cache/found-issues/autofix/<repo>/runs/<id>.log`.

Neither fixer ever runs git, gh or writes the ledger; every git, gh and
ledger step is a single bash `found-issues autofix …` call.

## Data flow: one issue, end to end

The lifecycle of a single issue from observation to closure:

1. **Notice** — Claude is working on task X. While reading `lib/foo.py`, sees a null check is missing at line 42. The found-issues rules (injected at SessionStart) say: log it.

2. **Log** — Claude runs `/found-issues:log src/foo.py:42 — null check missing (suggested: add guard)`. The slash command shells out to `bin/found-issues log ...`. The CLI:
   - Sources `lib/parse-entries.sh` (for `fi_find_issues_file`)
   - Sources `lib/canonicalize.sh` (for `fi_dedup_key`)
   - Resolves the issues file (`docs/found-issues.md` or creates it)
   - Computes dedup key, scans existing `[open]` entries
   - If no match, appends the new entry with today's date
   - Returns success + count

3. **Format check** — Claude's session ends; the next time Claude edits `docs/found-issues.md` directly via Write/Edit, the `format-enforcer` PreToolUse hook fires. If the edit would introduce a malformed line, it blocks (exit 2) with a helpful error.

4. **PR opens** — Some session later, Claude fixes the bug as part of task Y. After `gh pr create --title "fix: null check"`:
   - `post-bash-dispatch.sh` (PostToolUse on Bash) fires and extracts the PR number from stdout (`https://github.com/.../pull/42`)
   - It runs `found-issues annotate-pr 42 --hook-auto`, which cross-references the PR's diff against `[open]` entries. For each entry whose cited `path:line` falls inside a line the diff actually **modifies** (removes), the CLI appends `(PR: org/repo#42)` silently and reports the annotation in one line — no round-trip through Claude
   - Entries that match a touched file but whose cited line the diff did *not* change — or where several entries contest the same file — are **not** annotated. They surface as candidates: the hook prints them with the exact `found-issues annotate-pr 42 --pick <path:line>` (or `--all`) command for Claude to run after a symptom-level judgment call
   - Only under `FOUND_ISSUES_AUTO_ANNOTATE=off` does the hook fall back to the legacy flow of merely prompting Claude to run `/found-issues:annotate-pr 42` itself

5. **PR merges** — On GitHub, the PR merges to main. Claude isn't running.

6. **Next session** — Claude opens in the same repo. The `session-start.sh` SessionStart hook fires:
   - Runs `bin/found-issues sync` silently
   - The CLI's sync logic checks `[open]` entries with `(PR: ...)` annotations
   - For each: `gh pr view 42 --json state` → state is `MERGED`, base is the default branch
   - Flips the entry to `[fixed] (PR: org/repo#42) (fixed: 2026-05-08)`
   - SessionStart hook re-reads the (now smaller) `[open]` list and injects a lean summary into Claude's context: the critical entries, up to 3 entries for files not in the repo, and a pointer line. Each file's entries reach the agent later, when it first reads or edits that file (the first-touch hook)

7. **Status display** — At the same time, the SessionStart hook calls `found-issues status --format=plain` and includes the count in its output ("3 issues open"). The user sees this on session start.

8. **Done** — The entry is now `[fixed]` and stays as a historical record. The `[open]` count went down by one. Neither the user nor Claude touched the file directly — the loop closed automatically.

## Failure modes and fail-open philosophy

Hooks should never break a Claude session for environmental reasons.
Every hook implements one of these patterns:

```bash
if [[ -z "$REQUIRED_THING" ]]; then
  exit 0  # fail open
fi
```

Specifically, hooks fail open when:
- The CLI binary isn't found on PATH or in `${CLAUDE_PLUGIN_ROOT}/bin/`
- `lib/` isn't sourceable
- `gh` is not installed or not authenticated
- Required JSON fields are missing from the hook's stdin
- jq isn't installed (where used)

The cost of fail-open: a hook that silently no-ops because of a missing
prerequisite. The cost of fail-closed: a user can't get any work done
because a hook is broken. The latter is much worse.

The exception is `format-enforcer.sh` and `pre-branch-delete.sh` — these
exist *to* block. They block on actual format violations / missing
promotions, not on environmental issues. They still fail open if the
plugin can't even initialize (no lib available, etc.).

## Extension points

The system is designed to extend cleanly:

- **New annotation forms** — add a regex pattern to `lib/parse-entries.sh:fi_parse_entry`, update the format spec, update the format-enforcer's allowed-patterns list. Sync logic checks all annotations independently.

- **New hook events** — add a new `.sh` script in `hooks/`, register it in `hooks/hooks.json`. Source `lib/` files for parsing. Follow the fail-open pattern.

- **New CLI subcommand** — add a `cmd_xxx` function in `bin/found-issues`, dispatch in `main()`. Add a slash command file in `commands/` that delegates to it.

- **New mode** — extend `lib/detect-mode.sh:fi_detect_mode` with a new branch. Update `format-enforcer.sh`'s mode-aware behavior table. Document in `docs/modes.md`.

## What's NOT in the system

Worth being explicit about non-goals:

- **No web UI / dashboard.** The file is the interface. If you want a
  visual, render markdown.
- **No central server / sync across machines.** Each repo's
  `docs/found-issues.md` is the source of truth, committed to git.
- **No notifications.** SessionStart printout + statusline counter +
  Stop-hook acknowledgment are the only surfacing mechanisms.
- **No issue assignment / ownership / milestones.** This is a defect
  log, not a project management tool. If you need those, use GitHub
  issues.
- **No auto-priority sorting.** `[open]` entries are listed in the order
  they were logged. Critical entries are flagged with `[!]` but not
  re-sorted.
