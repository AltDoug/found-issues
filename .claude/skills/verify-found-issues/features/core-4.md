---
feature: Record, close and merge with 4.0
sources:
  - v4/src/commands.rs
  - v4/src/git.rs
  - v4/src/hook.rs
  - v4/src/kept.rs
  - v4/src/list.rs
  - v4/src/main.rs
  - v4/src/merge.rs
  - v4/src/name.rs
  - v4/src/observe.rs
  - v4/src/project.rs
  - v4/src/show.rs
  - v4/src/store.rs
  - v4/reader/src/
  - v4/package.py
  - v4/skills/found-issues.md
  - v4/Cargo.toml
proven: 2026-12-23
proven-hash: f4a23bb95fca
proven-sources: 2c43589aa191
---

## What it is

The 4.0 program (`v4/`) keeps the same Markdown list as 3.x. It records an issue under a
short ID, closes it in the branch of the fix, settles a merge conflict and tells a session
a few lines at its start. It is not the released plugin.

## Parts

- `log`, `list`, `show`, `close`, `reopen`, `later`, `ask`, `answer`.
- `merge` after a conflict in the list.
- `settings list project|private|off`.
- `hook` for the start of a session, the start of a subagent and a commit.

## How to get to it

Build it with `bash v4/build.bash` (Rust 1.89+). The block below does that and uses the
program by its full path, because `found-issues` in the sandbox is the 3.x command.

## Driving it

~~~bash
set -eo pipefail
export FOUND_ISSUES_AUTOFIX=off CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new core-4)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
export FI4="$PWD/v4/target/release/found-issues"
fi4() { $F run "$SB" "$FI4 $1"; }

# Record twice, once wrong. The list says what is open.
fi4 "log 'src/util.py:2 — divide has no zero check, and it should raise ValueError'"
$F has "$SB" 'Created docs/found-issues.md'
fi4 "log 'src/util.py:2 — divide has no zero check, and it should raise ValueError'"
$F has "$SB" 'Already recorded'
fi4 "log 'src/util.py:900 — too far down'" || true
$F rc "$SB" 2
$F has "$SB" 'lines, not 900'
fi4 "log 'src/app.sh:1 — starts twice'"
$F count "$SB" 2 '- [open]' docs/found-issues.md

# Two branches close different entries. The conflict keeps both.
$F run "$SB" 'git add -A && git commit -qm list && git switch -qc other'
fi4 "close src/app.sh:1"
$F run "$SB" 'git commit -qam other && git switch -q main'
fi4 "close src/util.py:2"
$F run "$SB" 'git commit -qam main; git merge other || true'
fi4 "log 'README — not now'" || true
$F has "$SB" 'has a merge conflict'
fi4 merge
$F has "$SB" 'Settled 1 conflict'
$F count "$SB" 2 '- [fixed]' docs/found-issues.md
$F lacks "$SB" '- [open]' docs/found-issues.md

# A session hears it, a private list never reaches Git, and off means off.
$F run "$SB" 'git commit -qm merged'
START='{"hook_event_name":"SessionStart","source":"startup","cwd":"'"$SB"'/repo"}'
fi4 "hook <<<'$START'"
$F has "$SB" 'no open issues'
fi4 'settings list private'
fi4 "log 'src/app.sh:2 — only for me'"
$F run "$SB" 'git status --porcelain'
$F silent "$SB"
fi4 'settings list off'
fi4 "hook <<<'$START'"
$F silent "$SB"
~~~

## What proves it works

Every check above passes, the last hook call prints nothing, and `git status` stays empty
while the list is private.

## Gotchas

- `found-issues` in the sandbox is 3.x. Always call 4.0 by its full path, as `fi4` does above.
- Don't let both versions write the same list in one drive.
- A commit hook reply needs a commit from the last minute, or its output in the payload.
