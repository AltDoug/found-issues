#!/usr/bin/env bash
# prompt-nudge.sh — UserPromptSubmit hook (3.2.1 stop-reminder hybrid).
#
# Claude's Stop hook arms the reminder, while first-touch.sh arms it on
# a successful Codex or Antigravity edit. Deliver it once alongside the
# next user prompt and mark it delivered. Zero forks when nothing is pending.
#
# Exit code: 0 always. Output: hookSpecificOutput.additionalContext JSON.

set -euo pipefail

IFS= read -r -d '' input || true

re='"session_id"[[:space:]]*:[[:space:]]*"([^"]*)"'
[[ "$input" =~ $re ]] || exit 0
sid="${BASH_REMATCH[1]}"
case "$sid" in ""|*[!A-Za-z0-9._-]*) exit 0 ;; esac   # a file name, nothing else
[[ -n "${HOME:-}" ]] || exit 0
state="$HOME/.claude/found-issues/reminded"
[[ -f "$state/$sid.nudge" || -f "$state/codex-$sid.nudge" || -f "$state/agy-$sid.nudge" ]] || exit 0
hook_dir="${BASH_SOURCE[0]%/*}"
[[ "$hook_dir" == "${BASH_SOURCE[0]}" ]] && hook_dir=.
# shellcheck source=../lib/harness.sh disable=SC1091
source "$hook_dir/../lib/harness.sh" 2>/dev/null || fi_detect_harness() { printf claude; }
harness="$(fi_detect_harness)"
if [[ "$harness" == codex || "$harness" == agy ]]; then
  case "${FOUND_ISSUES_STOP_REMINDER:-on}" in off|block) exit 0 ;; esac
  [[ "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" != on ]] || exit 0
  [[ "${FOUND_ISSUES_AUTOFIX_CHILD:-}" != 1 ]] || exit 0
  pending="$state/$harness-$sid.nudge"
  [[ -f "$pending" && ! -e "${pending}d" ]] || exit 0
  command -v jq >/dev/null 2>&1 || exit 0
  printf '%s' "$input" | jq -e --arg sid "$sid" '
    .hook_event_name == "UserPromptSubmit" and .session_id == $sid and ((.agent_id // "") == "")
  ' >/dev/null 2>&1 || exit 0
  # Link without overwriting to claim delivery even if edit and prompt hooks
  # overlap. The delivered file then prevents later edits arming it again.
  ln "$pending" "${pending}d" 2>/dev/null || exit 0
  rm -f "$pending" 2>/dev/null || true
  printf '%s\n' '{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"found-issues: your previous turn changed files. If you noticed any defect OUTSIDE that task (a bug, a broken contract, dead code, misleading docs), log it with found-issues log before continuing. No reply marker is needed."}}'
  exit 0
fi

pending="$state/$sid.nudge"
[[ -f "$pending" ]] || exit 0
mv -f "$pending" "${pending}d" 2>/dev/null || exit 0

# 3.10.0: the default (silent) mode asks for no reply marker; only block mode,
# where the Stop hook asks for one, keeps it in the reminder.
if [[ "${FOUND_ISSUES_STOP_REMINDER:-on}" == "block" ]]; then
  printf '%s\n' '{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"found-issues: your previous turn changed files but ended without a found-issues acknowledgment. If you noticed any defect OUTSIDE that task (a bug, a broken contract, dead code, misleading docs), log it with /found-issues:log. End this reply with one of <!-- found-issues-checked: none-noticed --> | <!-- found-issues-checked: logged --> | <!-- found-issues-checked: deferred -->."}}'
else
  printf '%s\n' '{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"found-issues: your previous turn changed files. If you noticed any defect OUTSIDE that task (a bug, a broken contract, dead code, misleading docs), log it with /found-issues:log before continuing. No reply marker is needed."}}'
fi
exit 0
