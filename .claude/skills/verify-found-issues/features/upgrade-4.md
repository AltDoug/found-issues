---
feature: Coming from 3.x to 4.0
sources:
  - v4/src/upgrade.rs
  - v4/src/show.rs
  - v4/src/main.rs
  - v4/src/hook.rs
proven: 2026-12-23
proven-hash: 0a9ebbd576dc
proven-sources: 2152911ecfad
---

## What it is

`found-issues upgrade` finds what 3.x left behind: its hooks in the user's Codex settings,
the short command `/fi`, the copied Git hook, and entries whose pull request is merged. It
shows them first and changes them with `--yes`. The status line block of 3.x keeps working,
and old commands say what to use now.

## Parts

- `upgrade`, `upgrade --yes`.
- `status --format segment|plain --cwd FOLDER`.
- The message in the first session after the update.
- The answers to 3.x commands.

## How to get to it

The block below lets the real 3.x command set everything up and then uses 4.0.

## Driving it

~~~bash
set -eo pipefail
export FOUND_ISSUES_AUTOFIX=off CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new upgrade-4)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
export FI4="$PWD/v4/target/release/found-issues"
fi4() { $F run "$SB" "$FI4 $1"; }

# 3.x sets itself up: hooks for Codex, a status line, /fi and the Git hook.
$F run "$SB" 'found-issues log "src/util.py:2 — divide has no zero check"'
$F run "$SB" 'mkdir -p ~/.codex ~/.claude && printf "#!/usr/bin/env bash\ninput=\$(cat)\nLINE1=mine\necho \"\$LINE1\"\n" > ~/.claude/statusline.sh'
$F run "$SB" 'found-issues install-codex-hooks --codex-home "$HOME/.codex"'
$F has "$SB" 'FOUND_ISSUES_HARNESS=codex' "$SB/home/.codex/hooks.json"
$F run "$SB" 'found-issues install-fi-alias && found-issues install-statusline'
$F run "$SB" 'cp "$FI_ROOT/hooks/pre-commit.sh" .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit'
LINE='printf "{\"workspace\":{\"current_dir\":\"%s\"}}" "$REPO" | bash ~/.claude/statusline.sh'
$F run "$SB" "$LINE"
$F has "$SB" '1 issue'

# The same status line with 4.0 as the only found-issues command.
$F run "$SB" "mkdir -p ~/new && ln -s $FI4 ~/new/found-issues && export PATH=~/new:\$PATH && $LINE"
$F has "$SB" '1 issue'

# The first session says once what is new. Looking changes nothing.
START='{"hook_event_name":"SessionStart","source":"startup","cwd":"'"$SB"'/repo"}'
fi4 "hook <<<'$START'"
$F has "$SB" 'has replaced version 3'
fi4 "hook <<<'$START'"
$F lacks "$SB" 'has replaced version 3'
fi4 upgrade
$F match "$SB" '^[0-9]+ hooks of version 3 are still in'
$F has "$SB" 'The short command /fi'
$F has "$SB" 'is the format check of version 3'
$F has "$SB" 'FOUND_ISSUES_HARNESS=codex' "$SB/home/.codex/hooks.json"

# With a yes everything of 3.x is gone, and a commit that its check refused goes through.
fi4 'upgrade --yes'
$F lacks "$SB" 'FOUND_ISSUES_HARNESS' "$SB/home/.codex/hooks.json"
$F gone "$SB" "$SB/home/.codex/found-issues"
$F has "$SB" 'found-issues:fix' "$SB/home/.claude/commands/fi.md"
fi4 "log 'src/app.sh:1 — starts twice since PR #12'"
$F run "$SB" 'git add -A && git commit -qm list'
$F rc "$SB" 0
fi4 upgrade
$F lacks "$SB" 'After a yes'
fi4 'annotate-pr 12' || true
$F rc "$SB" 2
$F has "$SB" 'belongs to version 3'
~~~

## What proves it works

Every check above passes. The hooks, the short command and the status line come from the
real 3.x command, not from copies in a test.

## Gotchas

- Merged pull requests need GitHub. `v4/tests/test_upgrade.py` covers them with a stand-in.
- After the release 3.x is no longer in this repository. Take it from the tag `v3.16.2` then.
