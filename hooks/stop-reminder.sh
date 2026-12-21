#!/usr/bin/env bash
# stop-reminder.sh — Stop hook
#
# Asks the model, once per session, whether it noticed anything out of scope.
# 3.10.0: silent by default — the ask reaches the model with the next prompt
# (hooks/prompt-nudge.sh) and nothing is shown. FOUND_ISSUES_STOP_REMINDER=block
# brings back the visible once-per-session block in sessions that edited code,
# which asks for a <!-- found-issues-checked: ... --> marker. Codex follows the
# same default (unreleased): it is never blocked unless block mode (or EVERY_TURN=on)
# is set. Codex registers no UserPromptSubmit hook, so there it is simply silent.
#
# Hook event: Stop
# Exit codes:
#   0  — allow stop (marker present, check skipped, or silent reminder queued)
#   2  — block stop (block mode, marker missing); message to stderr
#
# Stdin: JSON describing the hook event including transcript_path.

set -euo pipefail

# Read the payload once: the auto-fix fallback and both harness branches
# below use it.
IFS= read -r -d '' __fi_stop_input || true

# v3 auto-fix (spec §4.3): an item still queued at Stop gets launcher A.
# Runs before every opt-out below (the marker nudge being off must not
# strand a queued fix). Zero forks unless something is queued.
__fi_stop_dir="${BASH_SOURCE[0]%/*}"
[[ "$__fi_stop_dir" == "${BASH_SOURCE[0]}" ]] && __fi_stop_dir=.
if [[ -f "$__fi_stop_dir/../lib/autofix-queue.sh" && -f "$__fi_stop_dir/../lib/autofix-hook.sh" ]]; then
  # shellcheck source=../lib/autofix-queue.sh
  source "$__fi_stop_dir/../lib/autofix-queue.sh"
  # shellcheck source=../lib/autofix-hook.sh
  source "$__fi_stop_dir/../lib/autofix-hook.sh"
  __fi_engine=claude
  if [[ -f "$__fi_stop_dir/../lib/harness.sh" ]]; then
    # shellcheck source=../lib/harness.sh
    source "$__fi_stop_dir/../lib/harness.sh"
    __fi_engine="$(fi_detect_harness)"
  fi
  __fi_bin="${FOUND_ISSUES_BIN:-}"
  if [[ -z "$__fi_bin" ]]; then
    if [[ -x "$__fi_stop_dir/../bin/found-issues" ]]; then __fi_bin="$__fi_stop_dir/../bin/found-issues"
    else __fi_bin=found-issues; fi
  fi
  fi_afh_stop "$__fi_stop_input" "$__fi_engine" "$__fi_bin" || true
fi

# The Antigravity bridge supplies no Claude transcript for marker parsing.
[[ "${__fi_engine:-}" == agy ]] && exit 0
# Allow opt-out via env var (for users who installed but want it off)
if [[ "${FOUND_ISSUES_STOP_REMINDER:-on}" == "off" ]]; then
  exit 0
fi

# === Codex (FOUND_ISSUES_HARNESS=codex, set by install-codex-hooks) ===
#
# Silent by default, like Claude (see fi_codex_stop): the block below runs only
# in block mode. Successful patches arm a separate next-prompt reminder.
#
# Codex 0.159's Stop payload (stop.command.input schema in the binary) hands
# us the final reply as `last_assistant_message`, so the marker check needs no
# transcript parsing — the reason Codex was left out until 2026-10-03, when an
# operator noticed Codex sessions never logged anything. Same discipline as
# Claude: at most one block per session, only on a turn that used a tool
# (Codex tools all run through one `exec` custom tool, so "edited" cannot be
# told from "read"; a tool call is the closest signal), and the block is the
# JSON {"decision":"block","reason":...} from stop.command.output. A rollout
# we cannot read counts as a tool-using turn: the nudge is the only thing on
# Codex that asks the model to log at all.
fi_codex_stop() {
  # Opt-in only, the same rule as the Claude path (3.10.0): without
  # FOUND_ISSUES_STOP_REMINDER=block (or EVERY_TURN=on) Codex is never blocked.
  # A block there costs a second model message that is usually only the marker
  # line, which then replaces the real answer in `codex exec -o` and in what a
  # delegating parent receives (measured 2026-12-12, Codex 0.177.3).
  [[ "${FOUND_ISSUES_STOP_REMINDER:-on}" == "block" \
     || "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" == "on" ]] || exit 0
  command -v jq >/dev/null 2>&1 || exit 0
  local input="$__fi_stop_input" fields active msg tpath sid
  # \x1f, not a tab: tab is IFS whitespace, so an empty session_id would
  # collapse and shift the transcript path into $sid.
  fields="$(printf '%s' "$input" | jq -r '[(.stop_hook_active // false | tostring), (.session_id // ""), (.transcript_path // "")] | join("\u001f")' 2>/dev/null)" || exit 0
  IFS=$'\x1f' read -r active sid tpath <<<"$fields"
  [[ "$active" == "true" ]] && exit 0
  msg="$(printf '%s' "$input" | jq -r '.last_assistant_message // ""' 2>/dev/null || true)"
  [[ "$msg" == *'<!-- found-issues-checked:'* ]] && exit 0
  case "$sid" in *[!A-Za-z0-9._-]*) sid="" ;; esac
  local state_dir="$HOME/.claude/found-issues/reminded"
  if [[ "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" != "on" && -n "$sid" && -f "$state_dir/codex-$sid" ]]; then
    exit 0
  fi
  if [[ -n "$tpath" && -r "$tpath" ]]; then
    # Records after the turn's last task_started; any tool call = substantive.
    if ! LC_ALL=C awk '
        /"type":"task_started"/ { used = 0; next }
        /"type":"(custom_tool_call|function_call|local_shell_call)"/ { used = 1 }
        END { exit(used ? 0 : 1) }
      ' "$tpath" 2>/dev/null; then
      exit 0
    fi
  fi
  if [[ -n "$sid" ]] && mkdir -p "$state_dir" 2>/dev/null; then
    : > "$state_dir/codex-$sid" 2>/dev/null || true
    find "$state_dir" -type f -mtime +7 -delete 2>/dev/null || true
  fi
  jq -cn --arg r "found-issues: before you finish, check whether you noticed any defect OUTSIDE this task (a bug, a broken contract, dead code, misleading docs) while working. Log each one with \$fi-log (found-issues log '<path:line> — <symptom>'), then end your reply with exactly one of: <!-- found-issues-checked: none-noticed --> (nothing noticed), <!-- found-issues-checked: logged --> (you logged something), <!-- found-issues-checked: deferred --> (noticed, logging later). Asked once per session." \
    '{decision: "block", reason: $r}'
  exit 0
}
if [[ "${FOUND_ISSUES_HARNESS:-}" == "codex" ]]; then
  fi_codex_stop
fi

# Skip when there is no interactive operator to read the block message.
#
# Claude Code sets CLAUDE_CODE_ENTRYPOINT for every hook invocation:
#   - "cli"       — interactive terminal session (operator is watching)
#   - "sdk-cli"   — headless `claude -p` (one-shot or driven by automation)
#   - other       — direct SDK / future entrypoints (no human in the loop)
#
# The marker discipline is a human-operator habit: the operator reads each
# response, decides whether anything out-of-scope deserves logging, and acks
# via the marker. Dispatched / headless sessions have no addressee for that
# discipline — the model can't satisfy a requirement it has no context for,
# and stop_hook_active (above) only breaks immediate same-turn retry loops,
# not multi-turn confusion spirals where Claude reads the stderr, tries to
# "fix" it the wrong way, and burns turns without progress.
#
# Real-world incident 2026-05-22: orchard proposal-build sessions stalled
# 23 min with 0/23 tasks done because the dispatched Claude couldn't satisfy
# the marker convention. The hook here unconditionally skips when the
# session is not in interactive `cli` mode. Empty / missing entrypoint
# (e.g. local test invocations) is treated as `cli` so existing tests and
# direct hook runs keep the original enforcement behavior.
if [[ -n "${CLAUDE_CODE_ENTRYPOINT:-}" && "${CLAUDE_CODE_ENTRYPOINT}" != "cli" ]]; then
  exit 0
fi

# Codex v1: the marker discipline is Claude-only. Codex transcripts use a
# different rollout format the smart-fire parser below does not understand,
# and a Stop block it can't satisfy burns full-context turns. Fail open.
if [[ -z "${CLAUDE_CODE_ENTRYPOINT:-}" && -n "${PLUGIN_DATA:-}" ]]; then
  exit 0
fi

# The JSON payload, read from stdin at the top.
input="$__fi_stop_input"

# Honor stop_hook_active: when Claude Code re-fires Stop after a previous
# block, the assistant has already had its chance to add the marker. Exit
# 0 to break the loop. Required because Claude Code fires Stop *before*
# the final assistant text is flushed to the transcript file (tool
# results stream as tools run, but the closing text is buffered until
# end-of-turn), so the marker check below can race even when the
# assistant included the marker. Other Stop hooks in the wild (e.g.
# stop-tests-pass.sh) follow this same pattern.
# Builtin regexes, not jq (audit hook-7): every Stop of every turn runs this
# hook, and the jq + grep-fallback chain cost ~10 process creations before
# the once-per-session early exit could even fire.
_fi_re_active='"stop_hook_active"[[:space:]]*:[[:space:]]*true'
if [[ "$input" =~ $_fi_re_active ]]; then
  exit 0
fi

# Once per session (2.8.0). A 30-day harness audit (2026-09-13) counted 444
# of 669 Stop blocks as this marker check, and every block forces one more
# full-context request whose only content is the marker. The habit the block
# teaches is per SESSION, not per turn: the first missing marker in a session
# still blocks and asks for it; from then on this session's Stops pass, and
# the SessionStart injection of open entries keeps the ledger in view. State:
# one empty file per session under ~/.claude/found-issues/reminded/, written
# at block time, reaped after 7 days. FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on
# restores the pre-2.8.0 per-turn block. No session_id in the payload = no
# state, so a bare local invocation still blocks every time. Since 3.2.1 the
# block is for sessions that edited code only; see turn_edits_code below.
# Only a plain file-name charset is ever used (it names a state file), so a
# value with anything else — escapes included — reads as "no session_id".
session_id=""
_fi_re_sid='"session_id"[[:space:]]*:[[:space:]]*"([^"]*)"'
[[ "$input" =~ $_fi_re_sid ]] && session_id="${BASH_REMATCH[1]}"
case "$session_id" in *[!A-Za-z0-9._-]*) session_id="" ;; esac   # a file name, nothing else
REMINDED_DIR="$HOME/.claude/found-issues/reminded"
if [[ "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" != "on" \
      && -n "$session_id" && -f "$REMINDED_DIR/$session_id" ]]; then
  exit 0
fi

# 3.10.0 review: the silent default queues at most one reminder per session
# (.nudge, then .nudged once the prompt hook delivered it). Once either exists
# nothing below can change the outcome, so leave before the 4MB tail, the awk
# and the jq passes that every Stop of every turn would otherwise pay. Block
# mode (and EVERY_TURN, which implies it) still needs the transcript.
if [[ "${FOUND_ISSUES_STOP_REMINDER:-on}" != "block" \
      && "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" != "on" \
      && -n "$session_id" \
      && ( -e "$REMINDED_DIR/$session_id.nudge" || -e "$REMINDED_DIR/$session_id.nudged" ) ]]; then
  exit 0
fi

# Extract transcript_path
# Builtin when the JSON string has no escapes (always, for a real path on
# macOS/Linux); jq only to decode one that does (Windows backslashes).
transcript_path=""
_fi_re_tp='"transcript_path"[[:space:]]*:[[:space:]]*"([^"\\]*)"'
if [[ "$input" =~ $_fi_re_tp ]]; then
  transcript_path="${BASH_REMATCH[1]}"
elif command -v jq >/dev/null 2>&1; then
  transcript_path="$(printf '%s' "$input" | jq -r '.transcript_path // empty' 2>/dev/null || true)"
fi
if [[ -z "$transcript_path" ]]; then
  # Fallback: grep extraction
  transcript_path="$(printf '%s' "$input" \
    | grep -oE '"transcript_path"[[:space:]]*:[[:space:]]*"[^"]*"' \
    | sed -E 's/.*:[[:space:]]*"([^"]*)".*/\1/' \
    | head -1 || true)"
fi

# If we can't find the transcript, don't block — fail open.
if [[ -z "$transcript_path" || ! -f "$transcript_path" ]]; then
  exit 0
fi

# Smart-fire: only block when the most recent assistant turn included a
# substantive tool use — Edit/Write/MultiEdit/NotebookEdit, or a Bash command
# that MUTATES something. Pure-conversation turns (greetings, Q&A,
# brainstorm) and read-only Bash turns (`open <folder>`, `git status`,
# `cat`, `rg`) skip the marker requirement — those don't create code-change
# opportunities to notice issues against. Under bypass-permissions mode every
# turn carries a Bash call, so counting ANY Bash blocked a bare "opened the
# folder for you" reply: 54 of the 86 stop blocks in a 60-session audit
# (2026-08-28, F5) were on turns with zero Write/Edit.
#
# "Mutating" = a redirect (`>`/`>>`, not `2>&1` / `>/dev/null`), `sed -i` /
# `perl -i`, a file verb (mv cp rm mkdir rmdir touch ln tee chmod chown
# install rsync patch), a git write verb (commit push merge rebase
# cherry-pick revert apply am add rm mv checkout switch restore reset stash
# tag worktree), a gh write verb (pr create/merge/edit/…, issue/release/repo
# writes, `api -X POST|PATCH|PUT|DELETE`), a package-manager
# install/remove, or an interpreter fed a heredoc (`python3 - <<`). Quoted
# strings are dropped first so a `>` inside a commit message is text.
# Without jq the commands cannot be read out of the transcript, so any Bash
# counts — the pre-2.7.0 behaviour, fail-closed.
MUTATING_RE='(^|[[:space:];&|(])(mv|cp|rm|rmdir|mkdir|touch|ln|tee|chmod|chown|install|rsync|patch)([[:space:]]|$)'
MUTATING_RE="$MUTATING_RE"'|(^|[[:space:];&|(])(sed|perl)[[:space:]]+(-[A-Za-z]*i|--in-place)'
MUTATING_RE="$MUTATING_RE"'|(^|[[:space:];&|(])git([[:space:]]+-C[[:space:]]+[^[:space:]]+)?[[:space:]]+(commit|push|merge|rebase|cherry-pick|revert|apply|am|add|rm|mv|checkout|switch|restore|reset|stash|tag|worktree)([[:space:]]|$)'
MUTATING_RE="$MUTATING_RE"'|(^|[[:space:];&|(])gh[[:space:]]+(pr[[:space:]]+(create|merge|edit|close|reopen|ready|review|comment|checkout)|issue[[:space:]]+(create|edit|close|reopen|comment|delete|transfer|pin|unpin)|release[[:space:]]+(create|delete|edit|upload)|repo[[:space:]]+(create|delete|edit|archive|unarchive|rename|sync|fork|clone))([[:space:]]|$)'
MUTATING_RE="$MUTATING_RE"'|(^|[[:space:];&|(])gh[[:space:]]+api[[:space:]].*(-X|--method)[[:space:]]*(POST|PATCH|PUT|DELETE)'
MUTATING_RE="$MUTATING_RE"'|(^|[[:space:];&|(])(npm|pnpm|yarn|bun|uv|pip|pip3|cargo|brew)[[:space:]]+(install|add|remove|uninstall|update|upgrade|i)([[:space:]]|$)'
MUTATING_RE="$MUTATING_RE"'|(^|[[:space:]])(python3?|node|bun|ruby|perl|bash|sh|zsh)[[:space:]]+-[[:space:]]*<<'
MUTATING_RE="$MUTATING_RE"'|>'

bash_turn_mutates() { # $1 = the turn's transcript lines
  local cmds
  command -v jq >/dev/null 2>&1 || { grep -q '"name":"Bash"' <<< "$1"; return; }
  # Real transcripts: assistant message.content[] tool_use blocks. Also the
  # flat {"tool_uses":[…]} shape the fixtures use.
  cmds="$(printf '%s' "$1" | jq -R -r 'fromjson? | select(.type=="assistant")
      | ((.message | objects | .content[]?), (.tool_uses[]?)) | objects
      | select(.name=="Bash") | .input.command? // empty' 2>/dev/null || true)"
  [[ -n "$cmds" ]] || return 1
  printf '%s\n' "$cmds" \
    | sed "s/'[^']*'//g" \
    | sed -E 's/"([^"\\]|\\.)*"//g; s/[0-9]*>&[0-9]//g; s/[0-9&]*>>?[[:space:]]*\/dev\/null//g' \
    | grep -qE "$MUTATING_RE"
}

# 3.2.1 hybrid (ledger hooks/stop-reminder.sh:87): a scan of 101 transcripts
# found most once-per-session blocks bought a marker-only turn. Only a code
# edit still blocks; any other substantive turn gets one non-blocking
# reminder (hooks/prompt-nudge.sh hands it to the model with the next
# prompt). "Code" = an Edit/Write/MultiEdit/NotebookEdit whose path is not a
# doc file; a path this hook cannot read (no jq, no file_path) counts as
# code, so the block fails closed.
turn_edits_code() { # $1 = the turn's transcript lines
  local paths p
  grep -qE '"name":"(Edit|Write|MultiEdit|NotebookEdit)"' <<< "$1" || return 1
  command -v jq >/dev/null 2>&1 || return 0
  paths="$(printf '%s' "$1" | jq -R -r 'fromjson? | select(.type=="assistant")
      | ((.message | objects | .content[]?), (.tool_uses[]?)) | objects
      | select(.name == "Edit" or .name == "Write" or .name == "MultiEdit" or .name == "NotebookEdit")
      | ((.input | objects | (.file_path // .notebook_path)) // "") | if . == "" then "?" else . end' 2>/dev/null || true)"
  [[ -n "$paths" ]] || return 0
  while IFS= read -r p; do
    case "$p" in
      */CMakeLists.txt|CMakeLists.txt|*requirements*.txt|*constraints*.txt) return 0 ;;
      *.[mM][dD]|*.[mM][dD][xX]|*.[mM][aA][rR][kK][dD][oO][wW][nN]|*.[tT][xX][tT]|*.[rR][sS][tT]|*.[aA][dD][oO][cC]) ;;
      *) return 0 ;;
    esac
  done <<< "$paths"
  return 1
}
#
# Logic: walk back through the last ~4MB of transcript, find the most
# recent user message boundary, then check if any tool_use of a
# substantive type appears between that boundary and end-of-transcript.
#
# Important: Claude Code wraps tool_result content in a top-level
# `"type":"user"` envelope (role:"user" content:tool_result). Those are
# NOT real user-message boundaries — they appear mid-turn after every
# assistant tool_use. Detect them by the presence of `"tool_use_id"` on
# the same line and skip them when finding the turn boundary; otherwise
# every tool-call turn looks like "nothing happened after the user spoke"
# and smart-fire silently exits 0.
# The window is 4MB, not 16KB: one tool_result line (Bash stdout is written
# twice, in the message and in toolUseResult) can alone exceed 16KB and would
# push the turn's tool_use out of view, silently turning the marker off.
code_edit=1
recent_tail="$(tail -c 4194304 "$transcript_path" 2>/dev/null || true)"
if [[ -n "$recent_tail" ]]; then
  # Take everything after the last real user message marker (excluding
  # tool_result envelopes, which also carry "type":"user").
  # LC_ALL=C: awk processes bytes opaquely; without this, GNU awk under
  # UTF-8 locales (en_US.UTF-8 default on most Linux CI + dev environments)
  # can fail with `towc: multibyte conversion failure` on transcript content
  # containing em-dashes, check marks, smart quotes, etc. Our patterns are
  # all ASCII so byte-mode awk is sufficient. See tests/stop-reminder.bats
  # ("handles multibyte UTF-8 in transcript without awk towc errors").
  last_turn="$(printf '%s' "$recent_tail" | LC_ALL=C awk '
    /"type":"user"/ && !/"tool_use_id"/ { buf=""; next }
    { buf = buf "\n" $0 }
    END { print buf }
  ')"
  # If no substantive tool use in the most recent assistant turn, allow stop
  # Here-string, not a pipe: under pipefail, grep -q quitting early on a
  # match makes a large printf die of SIGPIPE, and the `!` read that as
  # "no match" (a >64KB turn skipped the marker).
  if ! grep -qE '"name":"(Edit|Write|MultiEdit|NotebookEdit)"' <<< "$last_turn" \
     && ! bash_turn_mutates "$last_turn"; then
    exit 0
  fi
  if turn_edits_code "$last_turn"; then
    # Remembered even when this turn carries the marker: a later doc-only
    # turn of a session that edited code still blocks.
    if [[ -n "$session_id" ]] && mkdir -p "$REMINDED_DIR" 2>/dev/null; then
      : > "$REMINDED_DIR/$session_id.code" 2>/dev/null || true
    fi
  else
    code_edit=0
  fi
fi

# Look for the marker in the current turn. 3.10.0 (issue #167): the last
# 8KB alone missed a marker a verbose turn wrote earlier; the turn read above
# covers it, and the 8KB tail still catches text flushed since that read.
#
# Brief retry: Claude Code fires Stop before the final assistant text is
# flushed to disk, so a first-pass check can miss a marker the assistant
# actually included. One short sleep gives the flush a chance to land
# before we block. If the marker still isn't present, stop_hook_active
# on the retry-fire (above) prevents an infinite block loop.
#
# The marker only counts in the assistant's own text. The turn is raw
# transcript JSONL, so a tool_result (a `cat` of the rules, a grep for the
# marker) or a tool_use input (an edited fixture) can carry the literal
# string without the assistant having written it.
text_has_marker() { # $1 = transcript lines (JSONL; the first may be a cut one)
  local texts
  # No jq: the assistant text cannot be told apart, so fall back to the raw
  # substring (the pre-3.10.0 behaviour, fail-open).
  command -v jq >/dev/null 2>&1 || { [[ "$1" == *'<!-- found-issues-checked:'* ]]; return; }
  # Real shape: message.content[] items of type "text". Also the flat
  # fixtures' string `message` and a string `content`.
  texts="$(printf '%s' "$1" | jq -R -r 'fromjson? | select(.type=="assistant")
      | (.message | if type=="string" then .
         elif type=="object" then (.content | if type=="string" then .
           elif type=="array" then (.[]? | objects | select(.type=="text") | .text? | strings)
           else empty end)
         else empty end)' 2>/dev/null || true)"
  [[ "$texts" == *'<!-- found-issues-checked:'* ]]
}
if text_has_marker "${last_turn:-}"; then
  exit 0
fi
for attempt in 1 2; do
  if text_has_marker "$(tail -c 8192 "$transcript_path" 2>/dev/null || true)"; then
    exit 0
  fi
  [[ $attempt -eq 1 ]] && sleep 0.3
done

# No code edited this session: one non-blocking reminder, no billed turn.
# FOUND_ISSUES_STOP_REMINDER_EVERY_TURN=on keeps the old block on every
# substantive turn. No session_id = nowhere to keep the reminder: allow.
if (( ! code_edit )) && [[ -n "$session_id" && -f "$REMINDED_DIR/$session_id.code" ]]; then
  code_edit=1
fi
[[ "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" == "on" ]] && code_edit=1
# 3.10.0: the block is opt-in. Claude Code shows a blocking Stop hook as a
# "Stop hook error" box the user scrolls past, and most blocks bought a
# marker-only turn (3.2.1 scan); by default a code-editing session gets the
# same silent reminder as any other.
if [[ "${FOUND_ISSUES_STOP_REMINDER:-on}" != "block" && "${FOUND_ISSUES_STOP_REMINDER_EVERY_TURN:-off}" != "on" ]]; then
  code_edit=0
fi
if (( ! code_edit )); then
  [[ -n "$session_id" ]] || exit 0
  [[ -e "$REMINDED_DIR/$session_id.nudge" || -e "$REMINDED_DIR/$session_id.nudged" ]] && exit 0
  if mkdir -p "$REMINDED_DIR" 2>/dev/null; then
    : > "$REMINDED_DIR/$session_id.nudge" 2>/dev/null || true
    find "$REMINDED_DIR" -type f -mtime +7 -delete 2>/dev/null || true
  fi
  exit 0
fi

# Remember that this session has been asked once (see the once-per-session
# note above), and reap week-old state so the dir never grows unbounded.
if [[ -n "$session_id" ]]; then
  if mkdir -p "$REMINDED_DIR" 2>/dev/null; then
    : > "$REMINDED_DIR/$session_id" 2>/dev/null || true
    find "$REMINDED_DIR" -type f -mtime +7 -delete 2>/dev/null || true
  fi
fi

# Block with an adaptive message. Verbosity:
#   FOUND_ISSUES_REMINDER_VERBOSITY=full  → 8-line educational form (default for new installs)
#   FOUND_ISSUES_REMINDER_VERBOSITY=terse → 1-line form (post-onboarding default)
#   FOUND_ISSUES_REMINDER_VERBOSITY=auto  → terse iff ~/.claude/found-issues/.onboarded exists
# Default is auto, which gracefully degrades verbosity once the user has seen
# the message enough times to internalize the marker options. Claude Code
# always displays the stderr text to the user — there is no API for hiding
# the reason while still passing it to Claude (verified 2026-05-13).
__fi_verbosity="${FOUND_ISSUES_REMINDER_VERBOSITY:-auto}"
if [[ "$__fi_verbosity" == "auto" ]]; then
  if [[ -f "$HOME/.claude/found-issues/.onboarded" ]]; then
    __fi_verbosity="terse"
  else
    __fi_verbosity="full"
  fi
fi

if [[ "$__fi_verbosity" == "terse" ]]; then
  # Carries the literal markers (audit prompt-12): this terse form is what
  # fires once a machine is onboarded, and naming the options without the
  # comment to copy left the model guessing the syntax.
  printf 'Stop blocked (once per session): end your reply with one of <!-- found-issues-checked: none-noticed --> (nothing out-of-scope noticed) | <!-- found-issues-checked: logged --> (logged with found-issues log) | <!-- found-issues-checked: deferred --> (noticed, logging later)\n' >&2
else
  cat >&2 <<'EOF'
Stop blocked: include a found-issues acknowledgment in your final message.

Add ONE of these as an HTML comment anywhere in your response:
  <!-- found-issues-checked: none-noticed -->
  <!-- found-issues-checked: logged -->
  <!-- found-issues-checked: deferred -->

The marker forces conscious consideration; it does not auto-detect issues.
Use /found-issues:log to log items frictionlessly.
EOF
fi
exit 2
