---
feature: Fix an issue with 4.0
sources:
  - v4/src/fix.rs
  - v4/src/work.rs
  - v4/src/ship.rs
  - v4/src/brief.rs
  - v4/src/careful.rs
  - v4/src/settings.rs
  - v4/src/hook.rs
  - v4/agents/
  - v4/skills/fix.md
proven: 2026-12-23
proven-hash: f5a0e75d7ab9
proven-sources: 1763dc382ea4
---

## What it is

`fix` leads one issue from the list to a pull request. The program names the next step, the
session starts the fix agent and the check agent, and a hook stores what they said. Without
GitHub the user sees the change first.

## Parts

- `fix start`, `fix next`, `fix ship`, `fix stop`, and `fix` for the state.
- `settings` with Auto-fix, Auto-merge, both models, the daily limit and what always waits.
- `hook` at the end of one of the two agents.

## How to get to it

Like [core-4](core-4.md): build it and call it by its full path. The drive below plays both
agents itself, so it needs no model and no account. The way through GitHub is covered with a
stand-in for `gh` in `v4/tests/test_fix.py`.

## Driving it

~~~bash
set -eo pipefail
export FOUND_ISSUES_AUTOFIX=off CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new fix-4)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
export FI4="$PWD/v4/target/release/found-issues"
fi4() { $F run "$SB" "$FI4 $1"; }
ended() {
  fi4 "hook <<<'{\"hook_event_name\":\"SubagentStop\",\"agent_type\":\"found-issues:$1\",\"last_assistant_message\":\"$2\",\"cwd\":\"$SB/repo\"}'"
}

# Reserve it. The answer names the agent, and nobody else can take it.
fi4 "log 'src/util.py:2 — divide has no zero check, and it should raise ValueError'"
ID=$(sed -n 's/^Recorded \([a-z0-9]*\):.*/\1/p' "$SB/tmp/.last" | head -1)
$F run "$SB" 'git add -A && git commit -qm list'
fi4 "fix start $ID"
$F has "$SB" 'found-issues:fixer'
fi4 "fix start $ID" || true
$F rc "$SB" 2
$F has "$SB" 'is being fixed right now'

# An agent without a commit is sent back. The user's own files stay as they are.
ended fixer 'I looked around.'
$F has "$SB" 'no commit and no answer'
$F run "$SB" "cd .claude/worktrees/found-issues-$ID && echo '# zero is refused' >> src/util.py && git commit -qam 'Refuse zero'"
ended fixer "DONE $ID: zero is refused"
$F silent "$SB"
$F run "$SB" 'git status --porcelain'
$F silent "$SB"

# Nothing is published without a verdict. A change after the check counts as a new one.
fi4 "fix ship $ID" || true
$F rc "$SB" 2
fi4 "fix next $ID"
$F has "$SB" 'found-issues:checker'
ended checker "PASS $ID: tried 3 inputs"
fi4 "fix next $ID"
$F has "$SB" "fix ship $ID"
$F run "$SB" "cd .claude/worktrees/found-issues-$ID && echo '# more' >> src/util.py && git commit -qam more"
fi4 "fix ship $ID" || true
$F has "$SB" 'not the change that was checked'
$F run "$SB" "cd .claude/worktrees/found-issues-$ID && git reset -q --hard HEAD~1"
fi4 "fix next $ID"
ended checker "PASS $ID: tried 3 inputs"
fi4 "fix next $ID"

# Without GitHub the user sees the change, and only a yes brings it in.
fi4 "fix ship $ID"
$F has "$SB" 'Nothing was published'
fi4 "fix ship $ID --apply"
$F has "$SB" 'is in this branch now'
$F count "$SB" 1 '- [fixed]' docs/found-issues.md
$F run "$SB" 'git worktree list | wc -l | tr -d " "; git branch --list "fix/*"'
$F is "$SB" '1'

# Auto-fix is off until the user wants it.
fi4 "log 'src/app.sh:1 — starts twice'"
$F lacks "$SB" 'Auto-fix'
fi4 'settings auto-fix on'
fi4 "log 'src/app.sh:2 — ends too early'"
$F has "$SB" 'Auto-fix is on'
~~~

## What proves it works

Every check above passes. The program refuses the second start, the missing verdict and the
changed commit, and the closed entry arrives together with the fix.

## Gotchas

- `found-issues` in the sandbox is 3.x. Always call 4.0 by its full path, as `fi4` does above.
- A real run with models costs about 0.20 to 0.40 dollars. Use small projects without private data.
