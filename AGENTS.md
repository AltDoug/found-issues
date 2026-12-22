# AGENTS.md — instructions for AI agents installing this

If a user has asked you to install `found-issues` on their behalf,
follow these instructions exactly. **Do not improvise.**

## How to install

These instructions cover the released 3.x plugin. Verify Bash, Git and
`jq` are available before installation. If `jq --version` fails, stop
and report the missing prerequisite. GitHub PR features also require
authenticated `gh`. For Codex use [the Codex steps](#installing-for-codex)
instead. In Claude Code, install through the marketplace.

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
- The bundled CLI in the plugin cache. Check PATH separately in a terminal.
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

Use Bash or zsh and the intended Codex profile. The following block was
tested with Codex CLI 0.179.0. It checks the installation result and uses
the bundled CLI without changing PATH. Stop if any step fails.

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

The explicit home matters on 3.x. The hook installer otherwise uses
`FOUND_ISSUES_CODEX_HOME` or `~/.codex`. It writes stable shims under
`found-issues/hooks/` and registers them in that profile's `hooks.json`.
Rerunning setup is safe. When upgrading to 3.16, review the new prompt
and T3 PR entries.

Start a new interactive Codex session and open `/hooks`. In 0.179.0 a clean
3.16.2 profile lists nine user hooks and no Found Issues plugin hooks.
Review the commands beginning with `env FOUND_ISSUES_HARNESS=codex`. If
nine plugin hooks are listed too, the plugin is older. Update it and leave
those off, or each hook runs twice. Never approve trust on the user's
behalf. Untrusted hooks can be skipped. Check the installation from the
same terminal with
`FOUND_ISSUES_CODEX_HOME="${CODEX_HOME:-$HOME/.codex}" "$fi_cli" doctor`.

The `$fi-status` skill reads the same project ledger as Claude Code.
Codex has no Found Issues statusline counter. The blocking Stop reminder
is opt-in. Set `FOUND_ISSUES_STOP_REMINDER=block` to request it.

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

On Codex, run the `$fi-uninstall` skill in Codex first. Then run the
following in the same terminal as setup. In a new terminal, set `fi_cli`
to the absolute path of `bin/found-issues` under the installed plugin
root first. Keep the marketplace if other plugins depend on it.

```bash
"$fi_cli" uninstall-codex-hooks --codex-home "${CODEX_HOME:-$HOME/.codex}" &&
codex plugin remove found-issues@altdoug-plugins
# Optional, only when removing the entire marketplace
# codex plugin marketplace remove altdoug-plugins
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
