---
feature: Coming from version 3
sources:
  - src/upgrade.rs
  - src/show.rs
  - src/main.rs
  - src/hook.rs
proven: 2026-12-25
proven-hash: a26fe42f88a0
proven-sources: 9ecc42f91f0b
---

## What it is

`found-issues upgrade` finds what version 3 left behind: its hooks in the user's Codex settings,
the short command `/fi`, the copied Git hook, and entries whose pull request is merged. It
shows them first and changes them with `--yes`. The status line block of version 3 keeps working,
and old commands say what to use now.

## Parts

- `upgrade`, `upgrade --yes`.
- `status --format segment|plain --cwd FOLDER`.
- The message in the first session after the update.
- The answers to commands of version 3.

## How to get to it

The block below takes the real version 3 out of its tag, lets it set everything up and then
uses this one. Your clone needs the tag `v3.16.2`.

## Driving it

~~~bash
set -eo pipefail
bash build.bash --bins --example gh
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new upgrade)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
found() { $F run "$SB" "found-issues $1"; }

# Version 3 sets itself up: hooks for Codex, a status line, /fi and the Git hook.
mkdir "$SB/v3" && git archive v3.16.2 | tar -x -C "$SB/v3"
OLD='export PATH=$SB/v3/bin:$PATH FOUND_ISSUES_AUTOFIX=off FOUND_ISSUES_SEGMENT_AUTOSYNC=off;'
$F run "$SB" "$OLD"' found-issues log "src/util.py:2 — divide has no zero check"'
$F run "$SB" 'mkdir -p ~/.codex ~/.claude && printf "#!/usr/bin/env bash\ninput=\$(cat)\nLINE1=mine\necho \"\$LINE1\"\n" > ~/.claude/statusline.sh'
$F run "$SB" "$OLD"' found-issues install-codex-hooks --codex-home "$HOME/.codex"'
$F has "$SB" 'FOUND_ISSUES_HARNESS=codex' "$SB/home/.codex/hooks.json"
$F run "$SB" "$OLD"' found-issues install-fi-alias && found-issues install-statusline'
$F run "$SB" 'cp "$SB/v3/hooks/pre-commit.sh" .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit'
LINE='printf "{\"workspace\":{\"current_dir\":\"%s\"}}" "$REPO" | bash ~/.claude/statusline.sh'
$F run "$SB" "$OLD $LINE"
$F has "$SB" '1 issue'

# The same status line with the new program.
$F run "$SB" "$LINE"
$F has "$SB" '1 issue'

# The first session says once what is new. Looking changes nothing.
START='{"hook_event_name":"SessionStart","source":"startup","cwd":"'"$SB"'/repo"}'
found "hook <<<'$START'"
$F has "$SB" 'has replaced version 3'
found "hook <<<'$START'"
$F lacks "$SB" 'has replaced version 3'
found upgrade
$F match "$SB" '^[0-9]+ hooks of version 3 are still in'
$F has "$SB" 'The short command /fi'
$F has "$SB" 'is the format check of version 3'
$F has "$SB" 'FOUND_ISSUES_HARNESS=codex' "$SB/home/.codex/hooks.json"

# With a yes everything of version 3 is gone, and a commit that its check refused goes through.
found 'upgrade --yes'
$F lacks "$SB" 'FOUND_ISSUES_HARNESS' "$SB/home/.codex/hooks.json"
$F gone "$SB" "$SB/home/.codex/found-issues"
$F has "$SB" 'found-issues:fix' "$SB/home/.claude/commands/fi.md"
found "log 'src/app.sh:1 — starts twice since PR #12'"
$F run "$SB" 'git add -A && git commit -qm list'
$F rc "$SB" 0
found upgrade
$F lacks "$SB" 'After a yes'
found 'annotate-pr 12' || true
$F rc "$SB" 2
$F has "$SB" 'belongs to version 3'
~~~

## What proves it works

Every check above passes. The hooks, the short command and the status line come from the
real version 3, not from copies in a test.

## Gotchas

- Merged pull requests need GitHub. `tests/test_upgrade.py` covers them with a stand-in.
