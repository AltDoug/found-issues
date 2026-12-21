# AGENTS.md — instructions for AI agents installing this

If a user has asked you to install `found-issues` on their behalf,
follow these instructions exactly. **Do not improvise.**

## How to install

This is a dual-harness plugin for Claude Code and OpenAI Codex. Install
via the plugin marketplace, then start a new session before running
setup (the plugin's hooks load at session boundary):

```
/plugin marketplace add AltDoug/claude-plugins
/plugin install found-issues
```

Then **start a new Claude Code session** so the plugin loads. Existing
sessions only pick it up after a fresh start; `/reload-plugins` works in
the *current* session if a restart isn't convenient.

In the new (or reloaded) session, run:

```
/found-issues:setup
```

**Run this — don't skip it as "optional".** It walks the user through
orientation and wires up the statusline counter (the main UX feedback
loop — without it, open-issue counts are easy to miss), the `/fi`
shortcut, and the optional per-repo git pre-commit hook. Skipping setup
leaves the plugin functional but invisible.

The plugin handles:

- File copying into the user's plugin cache
- Hook registration into their settings
- CLI binary placement onto PATH
- Injecting the agent rules into context every session (SessionStart hook)

**Do NOT**:

- Clone the repo and copy files manually
- Edit `~/.claude/settings.json` by hand to wire hooks
- `chmod +x` anything yourself
- Run `bash install.sh` (no such script exists — the marketplace install
  is the only path)
- Add `@found-issues-rules.md` to the user's CLAUDE.md (the rules ship as
  plugin's SessionStart hook injects them every session, no @-import needed)

## After installation

`/found-issues:setup` is the canonical onboarding moment — running it
once after the first install wires up the statusline (load-bearing for
discoverability) and offers the `/fi` shortcut + per-repo pre-commit
hook. If the user ran the first two commands themselves before asking
you, actively suggest they run setup now — don't wait to be asked.

Session-start onboarding is intentionally minimal: the SessionStart hook
prepends a **single italic hint line** pointing at `/found-issues:setup`
on the very first session ever (then never again), plus an at-most-daily
one-liner nudge if a broken statusline integration is detected. The full
setup flow itself never auto-fires — it stays explicit and opt-in via
`/found-issues:setup`. Rationale: a silent install was undiscoverable
(v0.1.5 regression), but hijacking the user's first prompt with a banner
is sloppy UX — one italic line is the compromise (v0.1.10).

## Installing for Codex

found-issues is dual-harness: the same plugin installs into OpenAI Codex.

```
codex plugin marketplace add AltDoug/claude-plugins
codex plugin add found-issues
```

(Codex CLI subcommands are `add` / `list` / `marketplace` / `remove` — there
is no `install` / `uninstall`.)

**Local checkout installs** (not the published marketplace) need a
`.agents/plugins/marketplace.json` manifest alongside the checkout:

```json
{
  "name": "found-issues-local",
  "interface": { "displayName": "Found Issues Local" },
  "plugins": [
    { "name": "found-issues",
      "source": { "source": "local", "path": "./plugins/found-issues" },
      "policy": { "installation": "AVAILABLE", "authentication": "ON_INSTALL" },
      "category": "Productivity" }
  ]
}
```

`source.path` is relative to the marketplace root, which must contain
`<name>/.codex-plugin/plugin.json`.

Codex CLI 0.144.5 removed the `plugin_hooks` feature — a plugin's own
`hooks.json` manifest pointer never loads there (verified; see
`docs/found-issues.md`). Skills still load automatically; hooks do not.
**Run this once, right after `codex plugin add`, to wire hooks into
Codex's stable user-level hooks file:**

```
found-issues install-codex-hooks
```

This installs SessionStart (rules + ledger injection), the format
enforcer, the branch-delete guard, the PostToolUse annotator, the
first-touch file hook and the Stop nudge into `$CODEX_HOME/hooks.json` (default `~/.codex/hooks.json`;
override with `--codex-home <path>` or `FOUND_ISSUES_CODEX_HOME`). It's
idempotent — safe to re-run. Since 2.10.3 each entry runs a stable shim
under `$CODEX_HOME/found-issues/hooks/` that picks the newest found-issues
in Codex's plugin cache at run time, so the entries stay byte-identical
across `codex plugin` updates: no re-run, and no new `/hooks` review, per
release. (Before 2.10.3 the entries pointed into the versioned cache dir
and had to be re-installed — and re-trusted — after every update.)

Then start a new Codex session. The SessionStart hook injects the agent
rules and any open ledger entries; skills are available as `fi-log`,
`fi-sync`, `fi-status`, etc. (explicitly via `$fi-log` mentions or
implicitly by description match).

The ledger is the same committed `docs/found-issues.md` in either harness —
a repo worked on from both Claude Code and Codex shares one ledger with no
migration or sync step. Known limitation on Codex: no statusline counter
(Codex has no statusline surface). The Stop-hook marker nudge is off on Codex
by default, as in Claude Code; `FOUND_ISSUES_STOP_REMINDER=block` turns it on
(once per session, on a turn that used a tool, read from
`last_assistant_message`). Since 3.16 a successful patch can arm one quiet reminder on the next
user prompt. When upgrading from earlier versions, rerun
`found-issues install-codex-hooks` and review the new prompt and T3 PR
entries in `/hooks`.

**After installing, trust the hooks:** Codex silently skips new
`hooks.json` entries until someone reviews them — open an interactive
Codex session and run `/hooks` once. `found-issues doctor` reports whether
the Codex hooks are wired, current and trusted.

## Other agents (Cursor, Aider, plain API)

The markdown format is portable — see
<https://github.com/AltDoug/found-issues/blob/main/docs/format-spec.md> —
but hooks and skills require Claude Code or Codex.

## Verifying the install worked

After `/plugin install found-issues`, ask the user to run:

```
/found-issues:status
```

If the plugin installed correctly, this command exists and runs (output
will likely be empty since they have no open entries yet, which is fine).

If the command isn't recognized, the install failed — check
`/plugin list` to see if `found-issues` is listed. If not, the
marketplace add step didn't work; retry it.

## Notes for restricted environments

Some Claude Code installations may have plugin marketplace access disabled
(corporate setups, sandboxed instances). If `/plugin marketplace add`
fails with a permissions error, tell the user to enable plugin
installation in their Claude Code settings, or contact their
administrator. There is no fallback installation path; do not attempt
to work around it.

## Updating

Users update via:

```
/plugin update found-issues
```

You don't need to handle this — Claude Code's plugin system manages
versions.

## Uninstalling

**Order matters.** Run the plugin's own cleanup *before* the platform
uninstall, or plugin-private state will be orphaned in `~/.claude/`.

```
/found-issues:uninstall                            # 1. plugin's own cleanup
/plugin uninstall found-issues                     # 2. platform uninstall
/plugin marketplace remove altdoug-plugins         # 3. (only if also removing the marketplace)
```

On Codex the same order applies, via the `fi-uninstall` skill before the
platform uninstall:

```
$fi-uninstall                                       # 1. plugin's own cleanup
found-issues uninstall-codex-hooks                  # 2. remove hooks.json entries
codex plugin remove found-issues                    # 3. platform uninstall
codex plugin marketplace remove altdoug-plugins     # 4. (only if also removing the marketplace)
```

Why the order: `/plugin uninstall` (Claude Code's built-in command) only
removes the plugin code itself — it does **not** invoke our `uninstall`
skill. If you run it first, the statusline segment, onboarding marker,
mode cache, and `/fi` alias all stay behind in `~/.claude/`. They're
invisible until reinstall, at which point they cause confusing state
mismatches (silent broken statusline counter, orphaned alias, etc.).

`/found-issues:uninstall` runs `found-issues uninstall` which removes
only files our installer ever touched (manifest-tracked, conservative).
Per-repo `docs/found-issues.md` and `docs/found-issues-archive.md` files
are intentionally preserved — they're the user's project data.

If the user has already run `/plugin uninstall found-issues` first
(the common mistake), the plugin's CLI is no longer on PATH. Tell them
either:

- Reinstall the plugin temporarily (`/plugin install found-issues`),
  then re-run `/found-issues:uninstall` in the right order; or
- Manually `rm -rf ~/.claude/found-issues ~/.cache/found-issues` and
  edit `~/.claude/statusline.sh` to remove the marker-bracketed block
  (between `# === found-issues plugin segment ===` and
  `# === end found-issues plugin segment ===`).
