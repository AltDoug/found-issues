---
feature: Fix an issue
sources:
  - src/fix.rs
  - src/turn.rs
  - src/work.rs
  - src/answers.rs
  - src/ship.rs
  - src/calm.rs
  - src/brief.rs
  - src/careful.rs
  - src/settings.rs
  - src/hook.rs
  - agents/
  - skills/fix.md
proven: 2026-12-25
proven-hash: 0e8af176a64a
proven-sources: 2cdeec27467b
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

Like [list](list.md): build it and call it by its full path. The drive below plays both
agents itself, so it needs no model and no account. The way through GitHub is covered with a
stand-in for `gh` in `tests/test_fix.py`.

## Driving it

~~~bash
set -eo pipefail
bash build.bash --bins --example gh
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new fix)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
found() { $F run "$SB" "found-issues $1"; }
ended() {
  found "hook <<<'{\"hook_event_name\":\"SubagentStop\",\"agent_type\":\"found-issues:$1\",\"last_assistant_message\":\"$2\",\"cwd\":\"$SB/repo\"}'"
}

# Reserve it. The answer names the agent, and nobody else can take it.
found "log 'src/util.py:2 — divide has no zero check, and it should raise ValueError'"
ID=$(sed -n 's/^Recorded \([a-z0-9]*\):.*/\1/p' "$SB/tmp/.last" | head -1)
$F run "$SB" 'git add -A && git commit -qm list'
found "fix start $ID"
$F has "$SB" 'found-issues:fixer'
found "fix start $ID" || true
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
found "fix ship $ID" || true
$F rc "$SB" 2
found "fix next $ID"
$F has "$SB" 'found-issues:checker'
# A check that was not done, or the line of a test, is no pass.
for said in "BLOCKED $ID: no database here" "FAIL $ID: it prints nothing. PASS src/other.test.ts"; do
  ended checker "$said"
  $F has "$SB" 'Your verdict is missing'
  found "fix ship $ID" || true
  $F rc "$SB" 2
done
ended checker "PASS $ID: tried 3 inputs"
found "fix next $ID"
$F has "$SB" "fix ship $ID"
$F run "$SB" "cd .claude/worktrees/found-issues-$ID && echo '# more' >> src/util.py && git commit -qam more"
found "fix ship $ID" || true
$F has "$SB" 'not the change that was checked'
$F run "$SB" "cd .claude/worktrees/found-issues-$ID && git reset -q --hard HEAD~1"
found "fix next $ID"
ended checker "PASS $ID: tried 3 inputs"
found "fix next $ID"

# Without GitHub the user sees the change, and only a yes brings it in.
found "fix ship $ID"
$F has "$SB" 'Nothing was published'
found "fix ship $ID --apply"
$F has "$SB" 'is in this branch now'
$F count "$SB" 1 '- [fixed]' docs/found-issues.md
$F run "$SB" 'git worktree list | wc -l | tr -d " "; git branch --list "fix/*"'
$F is "$SB" '1'

# Auto-fix is off until the user wants it.
found "log 'src/app.sh:1 — starts twice'"
$F lacks "$SB" 'Auto-fix'
found 'settings auto-fix on'
found "log 'src/app.sh:2 — ends too early'"
$F has "$SB" 'Auto-fix is on'
ID=$(sed -n 's/^Recorded \([a-z0-9]*\):.*/\1/p' "$SB/tmp/.last" | head -1)

# A session hears only the ID of what waits. Its text can come from anybody.
start() { found "hook <<<'{\"hook_event_name\":\"SessionStart\",\"source\":\"startup\",\"cwd\":\"$SB/repo\"}'"; }
start
$F has "$SB" 'waits now'
$F lacks "$SB" 'ends too early'

# An answer that stands only in the list is not the user's.
found "ask $ID 'One or two?'"
$F run "$SB" "sed -i.old 's/(decide: One or two?)/& (decided: nine)/' docs/found-issues.md && rm docs/*.old && git add -A && git commit -qm list"
found "fix start $ID --auto" || true
$F rc "$SB" 2
$F has "$SB" 'did not give in this clone'
found "answer $ID 'two'"
found "fix start $ID --auto"
$F has "$SB" 'The user decided: two'
$F lacks "$SB" 'nine'
found "fix stop $ID"

# Antigravity has no names for the agents. The program knows one by the order it was started with.
agy() { # EVENT CONVERSATION TOOL ARGS RESULT
  python3 -c 'import json, sys
e, who, tool, args, result, cwd = sys.argv[1:]
print(json.dumps({"hookEventName": e, "conversationId": who, "rootConversationId": "main", "cwd": cwd,
                  "toolCall": {"name": tool, "args": json.loads(args)}, "result": result}))' \
    "$@" "$SB/repo" > "$SB/tmp/event"
  found 'hook agy < ../tmp/event'
}
$F run "$SB" "ANTIGRAVITY_AGENT=1 found-issues fix start $ID"
$F has "$SB" 'the Model `Gemini Neon (Medium)`'
ORDER=$(python3 -c 'import json, sys
text = sys.stdin.read().split("exactly this Prompt:\n\n")[1].split("\n\nWhen its report")[0]
print(json.dumps({"TypeName": "self", "Prompt": text}))' < "$SB/tmp/.last")
agy PostToolUse main invoke_subagent "$ORDER" '{"conversationId":  "helper"}'
$F silent "$SB"
agy PreToolUse another send_message '{"Recipient": "main", "Message": "I looked around."}' ''
$F silent "$SB"
agy PreToolUse helper send_message '{"Recipient": "main", "Message": "I looked around."}' ''
$F has "$SB" '"decision":"deny"'
$F has "$SB" 'no commit and no answer'
agy PreToolUse helper send_message "{\"Recipient\": \"main\", \"Message\": \"BLOCKED $ID: no database here\"}" ''
$F silent "$SB"
found "fix stop $ID"

# A link that the project brings never gets the copy.
$F run "$SB" 'rm -rf .claude/worktrees && mkdir -p ../elsewhere .claude && ln -s ../../elsewhere .claude/worktrees && git add -f .claude/worktrees && git commit -qm link'
found "fix start $ID" || true
$F has "$SB" 'leads out of it'
$F run "$SB" 'ls ../elsewhere'
$F silent "$SB"
~~~

## What proves it works

Every check above passes. The program refuses the second start, the missing verdict and the
changed commit, and the closed entry arrives together with the fix. An answer that nobody gave
here and a link of the project get nowhere.

## Gotchas

- A real run with models costs about 0.20 to 0.40 dollars. Use small projects without private data.
