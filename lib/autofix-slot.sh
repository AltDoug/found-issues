#!/usr/bin/env bash
# autofix-slot.sh — 3.13.0: keep auto-fix from piling up on one machine. One
# test run at a time per machine (every repo, every found-issues process of
# this user), and lower CPU priority for what auto-fix launches. The repo lock
# (autofix-queue.sh) is per repo, so runs in different repos used to run their
# suites side by side at full priority.
#
# Sourced by bin/found-issues. Defines functions only.
# Compatible with bash 3.2+ (macOS system bash).
#
# The slot is the directory autofix/test-slot in the state dir: mkdir is the
# atomic test-and-set, as for the repo lock. Its owner file names the holder.
#
# Functions:
#   fi_af_slot_acquire <worktree> <log>
#   fi_af_slot_release
#   fi_af_slot_drop_item <id>
#   fi_af_slot_status
#   fi_af_slot_item_status <slot_wait value>
#   fi_af_nice_prefix <dir>

# AFI_*/FI_AF_* come from autofix-queue.sh / autofix-config.sh (SC2154), and
# the FI_AF_NICE*/SLOT_* set here are read by the other autofix libs (SC2034).
# shellcheck disable=SC2154,SC2034

# FI_AF_SLOT_HELD is the slot this process holds ("" = none);
# FI_AF_SLOT_DETACHED=1 marks a process nothing is waiting on.
# FI_AF_SLOT_ABORTED=1: the last run never started (its item was finished),
# so its rc says nothing about the suite.
FI_AF_SLOT_HELD="" FI_AF_SLOT_TOKEN="" FI_AF_SLOT_DETACHED="" FI_AF_SLOT_ABORTED=""
FI_AF_SL_TOKEN="" FI_AF_SL_PID="" FI_AF_SL_PSTART="" FI_AF_SL_SINCE="" FI_AF_SL_ITEM="" FI_AF_SL_LABEL=""
FI_AF_NICE=() FI_AF_NICED_TO=0
# Seconds this process has already waited for the slot. Inside a harness tool
# call the wait limit is one budget for the whole call: a red run and its
# re-run (fi_af_tests_pass) must not each wait the full limit.
FI_AF_SLOT_WAITED=0

# Where ps prints no start time (Git Bash) a reused pid cannot be told from
# the holder: there a slot nobody has touched for this long is abandoned. The
# holder touches it every 30 s while its tests run (fi_af_child).
FI_AF_SLOT_HEARTBEAT_STALE=600
# A holder that recorded no start time is on such a system (Git Bash), where
# kill -0 may not see a live process of another Windows session: its dead pid
# counts only once the heartbeat has also been silent this long.
FI_AF_SLOT_DEAD_SILENT=120
# A slot with no owner yet is between mkdir and the write, not abandoned.
FI_AF_SLOT_EMPTY_STALE=60
# A call made inside a harness tool call (an in-session fixer, `fix test`) is
# killed after 10 min by that tool, wait and suite together.
FI_AF_SLOT_CALL_WAIT=300

_fi_af_slot_path() {
  fi_af_root
  printf '%s/test-slot' "$FI_AF_ROOT"
}

# found-issues.autofix.testSlot of <dir>'s repo; on unless set false.
_fi_af_slot_on() {
  [[ "$(git -C "$1" config --type=bool --get found-issues.autofix.testSlot 2>/dev/null || true)" != false ]]
}

# How long to wait for the slot before running without it. A background run
# waits as long as one holder may legitimately run (the watchdog's cap). A
# call inside a harness tool call waits a few minutes only: waiting longer
# would get the call killed, and the fixer would read that as a failure.
_fi_af_slot_limit() {
  local v="${FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS:-}"
  if [[ "$v" =~ ^[0-9]+$ ]]; then printf '%s' "$((10#$v))"; return 0; fi
  if _fi_af_slot_in_call; then printf '%s' "$FI_AF_SLOT_CALL_WAIT"; return 0; fi
  printf '%s' $(( ${FI_AF_TIMEOUT_CAP_MIN:-120} * 60 ))
}

# rc 0 for a call made inside a harness tool call, which that tool kills
# after 10 min: not a background run, not a detached watcher.
_fi_af_slot_in_call() {
  [[ -z "${FI_AF_PID:-}" && -z "$FI_AF_SLOT_DETACHED" ]] \
    && [[ -n "${CLAUDECODE:-}" || -n "$(compgen -v CODEX_ 2>/dev/null || true)" ]]
}

# Reads <slot>/owner into FI_AF_SL_*; every field "" when there is none.
_fi_af_slot_read() {
  local line
  FI_AF_SL_TOKEN="" FI_AF_SL_PID="" FI_AF_SL_PSTART="" FI_AF_SL_SINCE="" FI_AF_SL_ITEM="" FI_AF_SL_LABEL=""
  [[ -f "$1/owner" ]] || return 0
  while IFS= read -r line || [[ -n "$line" ]]; do
    case "${line%%=*}" in
      token) FI_AF_SL_TOKEN="${line#*=}" ;;
      pid) FI_AF_SL_PID="${line#*=}" ;;
      pstart) FI_AF_SL_PSTART="${line#*=}" ;;
      since) FI_AF_SL_SINCE="${line#*=}" ;;
      item) FI_AF_SL_ITEM="${line#*=}" ;;
      label) FI_AF_SL_LABEL="${line#*=}" ;;
    esac
  done 2>/dev/null <"$1/owner" || true
  return 0
}

# rc 0 when the slot just read (FI_AF_SL_*) is abandoned: its pid is dead (and,
# when the holder recorded no start time, its heartbeat silent too), or alive
# with another start time (reused), or, where no start time can be read,
# alive but the heartbeat stopped. <full>=0 skips the checks that fork.
_fi_af_slot_stale() {
  local slot="$1" full="${2:-1}" mt age
  if [[ "$FI_AF_SL_PID" =~ ^[1-9][0-9]*$ ]] && ! kill -0 "$FI_AF_SL_PID" 2>/dev/null; then
    [[ -z "$FI_AF_SL_PSTART" ]] || return 0
    (( full )) || return 1
    age="$FI_AF_SLOT_DEAD_SILENT"
  elif [[ "$FI_AF_SL_PID" =~ ^[1-9][0-9]*$ ]]; then
    (( full )) || return 1
    _fi_af_pstart "$FI_AF_SL_PID"
    if [[ -n "$FI_AF_PSTART" && -n "$FI_AF_SL_PSTART" ]]; then
      _fi_af_pstart_same "$FI_AF_PSTART" "$FI_AF_SL_PSTART" && return 1
      return 0
    fi
    age="$FI_AF_SLOT_HEARTBEAT_STALE"
  else
    (( full )) || return 1
    age="$FI_AF_SLOT_EMPTY_STALE"
  fi
  mt="$(fi_file_mtime "$slot")"
  (( mt > 0 && $(date +%s) - mt >= age ))
}

# Remove a slot judged abandoned. One breaker at a time, and it looks again
# right before removing: a slot another waiter already broke and retook is
# left to its new holder. rc 0 only when this call removed it.
_fi_af_slot_break() {
  local slot="$1" token="$FI_AF_SL_TOKEN" brk="$1.break" mt rc=1
  if ! mkdir "$brk" 2>/dev/null; then
    # A mutex left by a breaker that died inside the break.
    mt="$(fi_file_mtime "$brk")"
    if (( mt > 0 && $(date +%s) - mt >= 60 )); then rmdir "$brk" 2>/dev/null || true; fi
    return 1
  fi
  _fi_af_slot_read "$slot"
  if [[ "$FI_AF_SL_TOKEN" == "$token" ]] && _fi_af_slot_stale "$slot"; then
    _fi_af_slot_remove "$slot" && rc=0
  fi
  rmdir "$brk" 2>/dev/null || true
  return "$rc"
}

# Moved aside first, so a waiter never sees a half-removed slot.
_fi_af_slot_remove() {
  local gone="$1.gone.$$.$RANDOM"
  mv "$1" "$gone" 2>/dev/null || return 1
  rm -rf "$gone"
}

_fi_af_slot_take() {
  local slot="$1" label="$2"
  mkdir "$slot" 2>/dev/null || return 1
  FI_AF_SLOT_TOKEN="$$.$RANDOM$RANDOM"
  _fi_af_pstart "$$"
  printf 'token=%s\npid=%s\npstart=%s\nsince=%s\nitem=%s\nlabel=%s\n' \
    "$FI_AF_SLOT_TOKEN" "$$" "$FI_AF_PSTART" "$(date +%s)" "${AFI_id:-}" "$label" >"$slot/owner" 2>/dev/null || true
  FI_AF_SLOT_HELD="$slot"
  # A test command that runs found-issues against this same state must not
  # wait for the slot its own run holds.
  export FOUND_ISSUES_TEST_SLOT="$slot"
}

# What the item log, status and the caller's stderr say.
_fi_af_slot_say() {
  [[ -z "${AFI_id:-}" || -z "${FI_AF_RUNS:-}" ]] || fi_af_log "$AFI_id" "$1"
  printf 'found-issues: %s\n' "$1" >&2
}

_fi_af_slot_holder() {
  local s="${FI_AF_SL_LABEL:-another run}"
  [[ -z "$FI_AF_SL_PID" ]] || s+=" (pid $FI_AF_SL_PID)"
  printf '%s' "$s"
}

# The waiting item's own mark, "<since>:<pid>", for `autofix status`.
_fi_af_slot_mark() {
  [[ -n "${AFI_id:-}" && -n "${FI_AF_ST:-}" && -f "$FI_AF_ST/running/$AFI_id" ]] || return 0
  fi_af_item_set "$FI_AF_ST/running/$AFI_id" slot_wait "$1" 2>/dev/null || true
}

# Cancelled or finished by another process: nothing should run for it now.
_fi_af_slot_item_gone() {
  [[ -n "${AFI_id:-}" && -n "${FI_AF_ST:-}" && -f "$FI_AF_ST/done/$AFI_id" ]]
}

# Take the machine's test slot before a run in <worktree>. rc 0 = run now:
# holding the slot, or without it (off, not creatable, or the wait limit
# passed: auto-fix never deadlocks on it). rc 1 = the item was finished while
# it waited, so nothing should run; <log> says so.
fi_af_slot_acquire() {
  local wt="$1" log="$2" slot label limit poll start waited=0 told=0 tries=0 touched=0 full
  FI_AF_SLOT_HELD="" FI_AF_SLOT_ABORTED=""
  _fi_af_slot_on "$wt" || return 0
  slot="$(_fi_af_slot_path)"
  [[ "${FOUND_ISSUES_TEST_SLOT:-}" == "$slot" && -d "$slot" ]] && return 0
  mkdir -p "${slot%/*}" 2>/dev/null || true
  label="${AFI_slug:-${FI_AF_SLUG:-}}"
  if [[ -n "${AFI_id:-}" ]]; then label="${label:+$label }item $AFI_id"
  else label="${label:+$label }test run in ${wt##*/}"; fi
  limit="$(_fi_af_slot_limit)"
  if _fi_af_slot_in_call; then
    limit=$(( limit > FI_AF_SLOT_WAITED ? limit - FI_AF_SLOT_WAITED : 0 ))
  fi
  poll="${FOUND_ISSUES_AUTOFIX_SLOT_POLL_SECS:-5}"
  [[ "$poll" =~ ^[1-9][0-9]*$ ]] || poll=5
  start=$SECONDS
  while :; do
    if _fi_af_slot_item_gone; then
      printf 'found-issues: item %s is already finished; the test command was not run\n' "$AFI_id" >"$log" 2>/dev/null || true
      _fi_af_slot_say "stopped waiting for the test slot: the item is already finished"
      FI_AF_SLOT_ABORTED=1
      return 1
    fi
    if [[ ! -d "$slot" ]] && _fi_af_slot_take "$slot" "$label"; then break; fi
    if [[ ! -d "$slot" ]]; then
      # Not held and not creatable (read-only state dir): three looks.
      tries=$((tries + 1))
      if (( tries >= 3 )); then
        _fi_af_slot_say "cannot create the test slot $slot; running without it"
        break
      fi
      sleep 1; continue
    fi
    tries=0
    _fi_af_slot_read "$slot"
    # The forking checks run on the first look, then about every 30 s.
    full=0
    if (( ! told || SECONDS - start - waited >= 30 )); then full=1; waited=$((SECONDS - start)); fi
    if _fi_af_slot_stale "$slot" "$full"; then
      if _fi_af_slot_break "$slot"; then continue; fi
    fi
    if (( SECONDS - start >= limit )); then
      _fi_af_slot_say "test slot still held by $(_fi_af_slot_holder) after $((SECONDS - start))s; running without it"
      break
    fi
    if (( ! told )); then
      told=1
      _fi_af_slot_say "waiting for the test slot, held by $(_fi_af_slot_holder); limit ${limit}s"
      _fi_af_slot_mark "$(date +%s):$$"
      [[ -z "${AFI_id:-}" ]] || fi_af_touch_lock "$AFI_id"
      touched=$SECONDS
    elif (( SECONDS - touched >= 30 )); then
      [[ -z "${AFI_id:-}" ]] || fi_af_touch_lock "$AFI_id"
      touched=$SECONDS
    fi
    sleep "$poll"
  done
  FI_AF_SLOT_WAITED=$(( FI_AF_SLOT_WAITED + SECONDS - start ))
  if (( told )); then
    _fi_af_slot_mark ""
    [[ -z "${AFI_id:-}" ]] || fi_af_touch_lock "$AFI_id"
    [[ -z "$FI_AF_SLOT_HELD" ]] || _fi_af_slot_say "got the test slot after $((SECONDS - start))s"
  fi
  return 0
}

# Give the slot back, only if it is still ours.
fi_af_slot_release() {
  [[ -n "$FI_AF_SLOT_HELD" ]] || return 0
  _fi_af_slot_read "$FI_AF_SLOT_HELD"
  if [[ "$FI_AF_SL_TOKEN" == "$FI_AF_SLOT_TOKEN" ]] && ! _fi_af_slot_remove "$FI_AF_SLOT_HELD"; then
    # Windows refuses to rename a folder a waiter is reading. A slot left
    # with our live pid would make our own next run wait on it; without its
    # owner it is at worst abandoned after FI_AF_SLOT_EMPTY_STALE seconds.
    rm -f "$FI_AF_SLOT_HELD/owner" 2>/dev/null || true
    rmdir "$FI_AF_SLOT_HELD" 2>/dev/null || true
  fi
  FI_AF_SLOT_HELD="" FI_AF_SLOT_TOKEN=""
  unset FOUND_ISSUES_TEST_SLOT
  return 0
}

# `autofix cancel`: a stopped run may not have released. Remove item <id>'s
# slot once its holder is gone; a live holder releases it itself.
fi_af_slot_drop_item() {
  local slot
  slot="$(_fi_af_slot_path)"
  _fi_af_slot_read "$slot"
  [[ -n "$1" && "$FI_AF_SL_ITEM" == "$1" ]] || return 0
  # `|| true`: the CLI runs under set -e, and a break another waiter is
  # doing at this moment returns 1. Cancel must still finish the item.
  _fi_af_slot_stale "$slot" && _fi_af_slot_break "$slot" || true
  return 0
}

_fi_af_slot_age() {
  local s=0
  [[ "$1" =~ ^[0-9]+$ ]] && s=$(( $(date +%s) - $1 ))
  (( s >= 0 )) || s=0
  if (( s >= 60 )); then printf '%dm%02ds' $(( s / 60 )) $(( s % 60 )); else printf '%ds' "$s"; fi
}

# One `autofix status` line while a live process holds the slot.
fi_af_slot_status() {
  local slot
  slot="$(_fi_af_slot_path)"
  [[ -d "$slot" ]] || return 0
  _fi_af_slot_read "$slot"
  [[ -n "$FI_AF_SL_PID" ]] || return 0
  _fi_af_slot_stale "$slot" && return 0
  printf 'Test slot: held by %s for %s\n' "$(_fi_af_slot_holder)" "$(_fi_af_slot_age "$FI_AF_SL_SINCE")"
}

# Under a running item: how long it has waited. <value> is "<since>:<pid>";
# a waiter that was killed leaves it behind, so a dead pid prints nothing.
fi_af_slot_item_status() {
  local since="${1%%:*}" pid="${1##*:}" slot
  [[ "$pid" =~ ^[1-9][0-9]*$ ]] && kill -0 "$pid" 2>/dev/null || return 0
  slot="$(_fi_af_slot_path)"
  _fi_af_slot_read "$slot"
  printf '      waiting for the test slot: %s, held by %s\n' "$(_fi_af_slot_age "$since")" "$(_fi_af_slot_holder)"
}

_fi_af_have_nice() { command -v nice >/dev/null 2>&1; }

# Sets FI_AF_NICE (the command prefix, empty for none) and FI_AF_NICED_TO for
# a child started in <dir>. found-issues.autofix.niceness, default 10, 0 =
# off. FOUND_ISSUES_NICED carries what is already applied, so a run inside an
# auto-fix child is not lowered twice.
fi_af_nice_prefix() {
  local want have="${FOUND_ISSUES_NICED:-0}"
  [[ "$have" =~ ^[0-9]+$ ]] || have=0
  FI_AF_NICE=() FI_AF_NICED_TO="$have"
  want="$(git -C "$1" config --get found-issues.autofix.niceness 2>/dev/null || true)"
  [[ -n "$want" ]] || want=10
  if [[ ! "$want" =~ ^[0-9]+$ ]] || (( 10#$want > 19 )); then
    fi_err "found-issues: found-issues.autofix.niceness=$want is not 0 to 19 — using 10"
    want=10
  fi
  (( 10#$want > 10#$have )) || return 0
  _fi_af_have_nice || return 0
  FI_AF_NICE=(nice -n "$(( 10#$want - 10#$have ))")
  FI_AF_NICED_TO="$((10#$want))"
}
