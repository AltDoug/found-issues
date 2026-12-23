---
feature: Record, close and merge
sources:
  - src/commands.rs
  - src/git.rs
  - src/hook.rs
  - src/kept.rs
  - src/list.rs
  - src/main.rs
  - src/merge.rs
  - src/name.rs
  - src/observe.rs
  - src/project.rs
  - src/show.rs
  - src/store.rs
  - reader/src/
  - package.py
  - skills/found-issues.md
  - Cargo.toml
proven: 2026-12-23
proven-hash: 1330e338763a
proven-sources: 7470619bb248
---

## What it is

The program keeps one Markdown list per project. It records an issue under a
short ID, closes it in the branch of the fix, settles a merge conflict and tells a session
a few lines at its start.

## Parts

- `log`, `list`, `show`, `close`, `reopen`, `later`, `ask`, `answer`.
- `merge` after a conflict in the list.
- `settings list project|private|off`.
- `hook` for the start of a session, the start of a subagent and a commit.

## How to get to it

The block below builds the program and uses it from the plugin, as a session does.

## Driving it

~~~bash
set -eo pipefail
bash build.bash --bins --example gh
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new list)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
found() { $F run "$SB" "found-issues $1"; }

# Record twice, once wrong. The list says what is open.
found "log 'src/util.py:2 — divide has no zero check, and it should raise ValueError'"
$F has "$SB" 'Created docs/found-issues.md'
found "log 'src/util.py:2 — divide has no zero check, and it should raise ValueError'"
$F has "$SB" 'Already recorded'
found "log 'src/util.py:900 — too far down'" || true
$F rc "$SB" 2
$F has "$SB" 'lines, not 900'
found "log 'src/app.sh:1 — starts twice'"
$F count "$SB" 2 '- [open]' docs/found-issues.md

# Two branches close different entries. The conflict keeps both.
$F run "$SB" 'git add -A && git commit -qm list && git switch -qc other'
found "close src/app.sh:1"
$F run "$SB" 'git commit -qam other && git switch -q main'
found "close src/util.py:2"
$F run "$SB" 'git commit -qam main; git merge other || true'
found "log 'README — not now'" || true
$F has "$SB" 'has a merge conflict'
found merge
$F has "$SB" 'Settled 1 conflict'
$F count "$SB" 2 '- [fixed]' docs/found-issues.md
$F lacks "$SB" '- [open]' docs/found-issues.md

# A session hears it, a private list never reaches Git, and off means off.
$F run "$SB" 'git commit -qm merged'
START='{"hook_event_name":"SessionStart","source":"startup","cwd":"'"$SB"'/repo"}'
found "hook <<<'$START'"
$F has "$SB" 'no open issues'
found 'settings list private'
found "log 'src/app.sh:2 — only for me'"
$F run "$SB" 'git status --porcelain'
$F silent "$SB"
found 'settings list off'
found "hook <<<'$START'"
$F silent "$SB"
~~~

## What proves it works

Every check above passes, the last hook call prints nothing, and `git status` stays empty
while the list is private.

## Gotchas

- A commit hook reply needs a commit from the last minute, or its output in the payload.
