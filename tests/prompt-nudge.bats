#!/usr/bin/env bats

load 'helpers'

setup() {
  fi_setup_tmp
  FIRST="$TEST_REPO_ROOT/hooks/first-touch.sh"
  PROMPT="$TEST_REPO_ROOT/hooks/prompt-nudge.sh"
  STATE="$HOME/.claude/found-issues/reminded"
}
teardown() { fi_teardown_tmp; }

codex_edit() {
  jq -nc --arg r "${1:-$'Exit code: 0\nWall time: 0 seconds\nOutput:\nSuccess'}" \
    --arg a "${2:-}" --arg s "${3:-s1}" --arg c "$PWD" '
      {hook_event_name:"PostToolUse", session_id:$s, cwd:$c, tool_name:"apply_patch",
       tool_input:{command:"*** Begin Patch\n*** Delete File: old.py\n*** End Patch"},
       tool_response:$r, agent_id:(if $a == "" then null else $a end)}'
}

agy_edit() {
  jq -nc --arg e "${1:-}" --arg t "${2:-Edit}" --arg c "$PWD" --arg r "${3-Edited old.py}" '
    {hook_event_name:"PostToolUse", session_id:"s1", cwd:$c, tool_name:$t,
     tool_input:{file_path:"old.py"}, tool_response:$r, tool_error:$e}'
}

prompt() {
  jq -nc --arg a "${1:-}" '{hook_event_name:"UserPromptSubmit", session_id:"s1", prompt:"next", agent_id:$a}'
}

assert_reminder() {
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '
    .hookSpecificOutput | .hookEventName == "UserPromptSubmit"
    and (.additionalContext | contains("No reply marker is needed.") and contains("found-issues log"))'
}

@test "codex: successful edits arm one quiet reminder delivered by the next main prompt" {
  export FOUND_ISSUES_HARNESS=codex
  run "$PROMPT" <<< "$(prompt)"
  [ -z "$output" ]
  run "$FIRST" <<< "$(codex_edit)"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ -f "$STATE/codex-s1.nudge" ]
  run "$PROMPT" <<< "$(prompt child)"
  [ -z "$output" ]
  [ -f "$STATE/codex-s1.nudge" ]
  run "$PROMPT" <<< "$(prompt)"
  assert_reminder
  [ -f "$STATE/codex-s1.nudged" ]
  "$FIRST" <<< "$(codex_edit)"
  [ ! -e "$STATE/codex-s1.nudge" ]
  run "$PROMPT" <<< "$(prompt)"
  [ -z "$output" ]
}

@test "codex: main-session reminders skip failed edits, subagents and child fixers" {
  export FOUND_ISSUES_HARNESS=codex
  "$FIRST" <<< "$(codex_edit $'Exit code: 1\nExit code: 0')"
  "$FIRST" <<< "$(codex_edit 'Exit code: 01')"
  "$FIRST" <<< "$(codex_edit '' child)"
  FOUND_ISSUES_AUTOFIX_CHILD=1 "$FIRST" <<< "$(codex_edit)"
  "$FIRST" <<< "$(codex_edit '' '' '../escape')"
  [ ! -e "$STATE" ]
}

@test "agy: a successful bridged edit arms once, while failures and reads do not" {
  export AGENT_HARNESS=antigravity
  "$FIRST" <<< "$(agy_edit 'permission denied')"
  "$FIRST" <<< "$(agy_edit '' Read)"
  "$FIRST" <<< "$(agy_edit '' Edit '')"
  "$FIRST" <<< "$(agy_edit | jq '.agent_id = "child"')"
  [ ! -e "$STATE" ]
  run "$FIRST" <<< "$(agy_edit '' Write)"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ -f "$STATE/agy-s1.nudge" ]
  run "$PROMPT" <<< "$(prompt)"
  assert_reminder
  [ -f "$STATE/agy-s1.nudged" ]
  "$FIRST" <<< "$(agy_edit)"
  run "$PROMPT" <<< "$(prompt)"
  [ -z "$output" ]
}

@test "quiet reminder: off and block modes suppress arming and delivery" {
  export FOUND_ISSUES_HARNESS=codex
  for mode in off block; do
    FOUND_ISSUES_STOP_REMINDER="$mode" "$FIRST" <<< "$(codex_edit)"
    [ ! -e "$STATE" ]
  done
  FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on "$FIRST" <<< "$(codex_edit)"
  [ ! -e "$STATE" ]
  "$FIRST" <<< "$(codex_edit)"
  for mode in off block; do
    FOUND_ISSUES_STOP_REMINDER="$mode" run "$PROMPT" <<< "$(prompt)"
    [ -z "$output" ]
    [ -f "$STATE/codex-s1.nudge" ]
  done
  FOUND_ISSUES_AUTOFIX_CHILD=1 run "$PROMPT" <<< "$(prompt)"
  [ -z "$output" ]
  [ -f "$STATE/codex-s1.nudge" ]
}
