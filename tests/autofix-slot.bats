#!/usr/bin/env bats
# 3.13.0: one auto-fix test run at a time per machine, and lower CPU priority
# for what auto-fix launches. No wall-clock assertions: order is read from
# marker files the test commands and the tests themselves write.

load 'helpers'
load 'autofix-helpers'

setup() {
  fi_setup_tmp; fi_af_fixture
  source "$FI_BIN"; fi_af_context
  export FOUND_ISSUES_AUTOFIX_SLOT_POLL_SECS=1
  SLOT="$FOUND_ISSUES_STATE_DIR/autofix/test-slot"
  EV="$TMP/events"; : >"$EV"
  HOLDERS=()
}

teardown() {
  : >"$TMP/go"
  local p
  for p in ${HOLDERS[@]+"${HOLDERS[@]}"}; do wait "$p" 2>/dev/null || true; done
  fi_teardown_tmp
}

# A second repo with its own origin slug, sharing this test's state dir.
other_repo() {
  git init -q -b main "$TMP/other"
  git -C "$TMP/other" remote add origin https://github.com/foo/other.git
}

# Poll for a condition; the bound only stops a broken test from hanging.
wait_until() {
  local n=0
  until eval "$1"; do
    sleep 0.2; n=$((n + 1))
    (( n < 600 )) || { echo "never true: $1"; return 1; }
  done
}

# A run in <dir> that holds the slot until $TMP/go exists.
start_holder() {
  local dir="${1:-$REPO}"
  ( cd "$dir" && fi_af_run_tests "$dir" \
      "echo start-a >>'$EV'; while [ ! -f '$TMP/go' ]; do sleep 0.2; done; echo end-a >>'$EV'" \
      "$TMP/a.log" ) 3>&- &
  HOLDERS+=("$!")
  wait_until "grep -q start-a '$EV'"
}

# A slot owned by someone else: <pid> [<pstart>] [<token>].
fake_slot() {
  mkdir -p "$SLOT"
  printf 'token=%s\npid=%s\npstart=%s\nsince=%s\nitem=%s\nlabel=%s\n' \
    "${3:-fake.1}" "$1" "${2:-}" "$(date +%s)" "${4:-}" "foo/elsewhere item x" >"$SLOT/owner"
}

dead_pid() { sh -c 'echo $$'; }

@test "slot: a run in a second repo waits until the first has finished" {
  other_repo
  start_holder "$REPO"
  ( cd "$TMP/other" && fi_af_run_tests "$TMP/other" "echo start-b >>'$EV'" "$TMP/b.log" ) 2>"$TMP/b.err" 3>&- &
  HOLDERS+=("$!")
  wait_until "grep -q 'waiting for the test slot' '$TMP/b.err'"
  grep -q 'held by foo/bar' "$TMP/b.err"
  ! grep -q start-b "$EV" || false
  : >"$TMP/go"
  wait "${HOLDERS[1]}"
  [ "$(tr '\n' ' ' <"$EV")" = "start-a end-a start-b " ]
  grep -q 'got the test slot after' "$TMP/b.err"
  [ ! -d "$SLOT" ]
}

@test "slot: released after a passing and a failing run" {
  fi_af_run_tests "$REPO" 'test -d "$FOUND_ISSUES_TEST_SLOT"' "$TMP/a.log"
  [ ! -d "$SLOT" ]
  run fi_af_run_tests "$REPO" 'exit 3' "$TMP/a.log"
  [ "$status" -eq 3 ]
  [ ! -d "$SLOT" ]
}

@test "slot: released when the watchdog kills the run" {
  rc=0
  FOUND_ISSUES_AUTOFIX_TIMEOUT_SECS=1 fi_af_run_tests "$REPO" 'sleep 60' "$TMP/a.log" || rc=$?
  [ "$rc" -eq 124 ]
  [ "$FI_AF_CHILD_TIMEDOUT" = 1 ]
  [ ! -d "$SLOT" ]
}

@test "slot: the watchdog and the measured time start only once the slot is held" {
  fake_slot $$
  fi_af_child() { FI_AF_CHILD_STARTED_WITH="${FI_AF_SLOT_HELD:-none}"; date +%s >"$TMP/child-at"; return 0; }
  ( sleep 3; date +%s >"$TMP/freed-at"; rm -rf "$SLOT" ) 3>&- &
  HOLDERS+=("$!")
  fi_af_run_tests "$REPO" 'true' "$TMP/a.log" 2>/dev/null
  [ "$FI_AF_CHILD_STARTED_WITH" = "$SLOT" ]
  [ "$(cat "$TMP/child-at")" -ge "$(cat "$TMP/freed-at")" ]
  [ "$FI_AF_LAST_RUN_START" -ge "$(cat "$TMP/freed-at")" ]
}

@test "slot: a wait longer than the run limit does not time the run out" {
  fake_slot $$
  ( sleep 4; rm -rf "$SLOT" ) 3>&- &
  HOLDERS+=("$!")
  # The limit is 3 s and the wait 4 s: a clock that counted the wait fires.
  FOUND_ISSUES_AUTOFIX_TIMEOUT_SECS=3 fi_af_run_tests "$REPO" 'true' "$TMP/a.log" 2>"$TMP/err"
  [ -z "$FI_AF_CHILD_TIMEDOUT" ]
  grep -q 'got the test slot' "$TMP/err"
}

@test "slot: a dead holder's slot is taken over" {
  fake_slot "$(dead_pid)" 1
  fi_af_run_tests "$REPO" "cp '$SLOT/owner' '$TMP/seen'" "$TMP/a.log" 2>"$TMP/err"
  grep -qx "pid=$$" "$TMP/seen"
  ! grep -q 'without it' "$TMP/err" || false
  [ ! -d "$SLOT" ]
}

@test "slot: a live pid with another start time is a reused pid" {
  _fi_af_pstart $$
  [ -n "$FI_AF_PSTART" ] || skip "ps prints no start time here"
  fake_slot $$ 100000
  FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS=30 fi_af_run_tests "$REPO" 'true' "$TMP/a.log" 2>"$TMP/err"
  ! grep -q 'without it' "$TMP/err" || false
  [ ! -d "$SLOT" ]
}

@test "slot: without a start time a silent holder is abandoned, a fresh one is not" {
  _fi_af_pstart() { FI_AF_PSTART=""; }
  fake_slot $$
  _fi_af_slot_read "$SLOT"
  run _fi_af_slot_stale "$SLOT"
  [ "$status" -eq 1 ]
  touch -t 202001010000 "$SLOT"
  run _fi_af_slot_stale "$SLOT"
  [ "$status" -eq 0 ]
}

@test "slot: a dead pid with no recorded start time needs a silent heartbeat too" {
  fake_slot "$(dead_pid)"
  _fi_af_slot_read "$SLOT"
  run _fi_af_slot_stale "$SLOT"
  [ "$status" -eq 1 ]
  run _fi_af_slot_stale "$SLOT" 0
  [ "$status" -eq 1 ]
  touch -t 202001010000 "$SLOT"
  run _fi_af_slot_stale "$SLOT"
  [ "$status" -eq 0 ]
}

@test "slot: an epoch against ps's own text for the same start time is the same process" {
  # 1700000000 is Tue Nov 14 22:13:20 2023 UTC.
  _fi_af_pstart_same 1700000000 "Tue Nov 14 22:13:20 2023"
  _fi_af_pstart_same "Tue Nov 14 22:13:20 2023" 1700000000
  # Text date cannot read is unknown: the pid alone decides.
  _fi_af_pstart_same 1700000000 "no such date"
  run _fi_af_pstart_same 1700000000 "Mon Jan 1 00:00:00 1990"
  [ "$status" -eq 1 ]
  run _fi_af_pstart_same "Mon Jan 1 00:00:00 1990" 1700000000
  [ "$status" -eq 1 ]
}

@test "slot: inside a harness tool call the wait limit is one budget for the whole call" {
  unset FI_AF_PID
  fake_slot $$
  export CLAUDECODE=1 FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS=2
  fi_af_run_tests "$REPO" 'true' "$TMP/a.log" 2>"$TMP/err1"
  grep -q 'waiting for the test slot' "$TMP/err1"
  grep -q 'running without it' "$TMP/err1"
  # The budget is spent: the next run of this process does not wait again.
  fi_af_run_tests "$REPO" 'true' "$TMP/b.log" 2>"$TMP/err2"
  grep -q 'running without it' "$TMP/err2"
  ! grep -q 'waiting for the test slot' "$TMP/err2" || false
  # A background run gets the full limit each time.
  unset CLAUDECODE
  while IFS= read -r v; do unset "$v"; done < <(compgen -v CODEX_ || true)
  fi_af_run_tests "$REPO" 'true' "$TMP/c.log" 2>"$TMP/err3"
  grep -q 'waiting for the test slot' "$TMP/err3"
}

@test "slot: a slot with no owner yet is left alone, an old one is broken" {
  mkdir -p "$SLOT"
  _fi_af_slot_read "$SLOT"
  run _fi_af_slot_stale "$SLOT"
  [ "$status" -eq 1 ]
  touch -t 202001010000 "$SLOT"
  fi_af_run_tests "$REPO" 'true' "$TMP/a.log"
  [ ! -d "$SLOT" ]
}

@test "slot: a breaker looks again and leaves a slot someone else retook" {
  fake_slot "$(dead_pid)" 1 old.1
  _fi_af_slot_read "$SLOT"
  rm -rf "$SLOT"; fake_slot $$ "" new.2
  FI_AF_SL_TOKEN=old.1
  run _fi_af_slot_break "$SLOT"
  [ "$status" -eq 1 ]
  grep -qx 'token=new.2' "$SLOT/owner"
  [ ! -d "$SLOT.break" ]
}

@test "slot: release leaves a slot that is no longer ours" {
  fi_af_slot_acquire "$REPO" "$TMP/a.log"
  printf 'token=other.9\npid=%s\n' "$$" >"$SLOT/owner"
  fi_af_slot_release
  [ -d "$SLOT" ]
}

@test "slot: release still frees the slot when it cannot be renamed" {
  fi_af_slot_acquire "$REPO" "$TMP/a.log"
  _fi_af_slot_remove() { return 1; }
  fi_af_slot_release
  [ ! -d "$SLOT" ]
}

@test "slot: past the wait limit the run goes ahead and says so once" {
  fake_slot $$
  AFI_id=t1
  FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS=0 fi_af_run_tests "$REPO" "echo ran >>'$EV'" "$TMP/a.log" 2>"$TMP/err"
  grep -qx ran "$EV"
  [ "$(grep -c 'running without it' "$FI_AF_RUNS/t1.log")" -eq 1 ]
  grep -q 'still held by foo/elsewhere item x' "$TMP/err"
  # The holder keeps its slot.
  grep -qx 'token=fake.1' "$SLOT/owner"
}

@test "slot: a slot that cannot be created never blocks a run" {
  mkdir -p "$FOUND_ISSUES_STATE_DIR/autofix"
  : >"$SLOT"
  fi_af_run_tests "$REPO" "echo ran >>'$EV'" "$TMP/a.log" 2>"$TMP/err"
  grep -qx ran "$EV"
  grep -q 'cannot create the test slot' "$TMP/err"
}

@test "slot: testSlot false runs beside a held slot" {
  git config found-issues.autofix.testSlot false
  fake_slot $$
  fi_af_run_tests "$REPO" 'test -z "${FOUND_ISSUES_TEST_SLOT:-}"' "$TMP/a.log" 2>"$TMP/err"
  [ ! -s "$TMP/err" ]
  grep -qx 'token=fake.1' "$SLOT/owner"
}

@test "slot: a test command that runs a test again does not wait for itself" {
  fi_af_slot_acquire "$REPO" "$TMP/a.log"
  ( FI_AF_SLOT_HELD=""; FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS=0
    fi_af_run_tests "$REPO" 'true' "$TMP/b.log" ) 2>"$TMP/err"
  [ ! -s "$TMP/err" ]
  [ -d "$SLOT" ]
  fi_af_slot_release
}

@test "slot: the wait limit is short only inside a harness tool call" {
  unset FI_AF_PID CLAUDECODE FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS
  while IFS= read -r v; do unset "$v"; done < <(compgen -v CODEX_ || true)
  [ "$(_fi_af_slot_limit)" -eq 7200 ]
  [ "$(CLAUDECODE=1 _fi_af_slot_limit)" -eq 300 ]
  [ "$(CODEX_SANDBOX=1 _fi_af_slot_limit)" -eq 300 ]
  [ "$(CLAUDECODE=1 FI_AF_PID=$$ _fi_af_slot_limit)" -eq 7200 ]
  [ "$(CLAUDECODE=1 FI_AF_SLOT_DETACHED=1 _fi_af_slot_limit)" -eq 7200 ]
}

# Queue the fixture's entry (setup has sourced the CLI already); sets ID.
queue_item() {
  fi_af_queue_spot "$(grep -m1 '^- \[open\]' docs/found-issues.md)" >/dev/null
  ID="$(ls "$FI_AF_ST/queue" | head -1)"
  QITEM="$FI_AF_ST/queue/$ID"
}

# A running spot item <id> that holds the repo lock.
running_item() {
  queue_item
  mv "$QITEM" "$FI_AF_ST/running/$ID"
  fi_af_lock "$ID"
  fi_af_item_read "$FI_AF_ST/running/$ID"
}

@test "slot: a waiting item shows in its log and in status, and keeps the repo lock fresh" {
  fake_slot $$
  running_item
  touch -t 202001010000 "$FI_AF_ST/lock"
  ( fi_af_run_tests "$REPO" "echo ran >>'$EV'" "$TMP/a.log" ) 2>/dev/null 3>&- &
  HOLDERS+=("$!")
  wait_until "grep -q '^slot_wait=[0-9]' '$FI_AF_ST/running/$ID'"
  grep -q 'waiting for the test slot, held by foo/elsewhere item x' "$FI_AF_RUNS/$ID.log"
  [ "$(fi_file_mtime "$FI_AF_ST/lock")" -gt 1600000000 ]
  run "$FI_BIN" autofix status
  [[ "$output" == *"Test slot: held by foo/elsewhere item x (pid $$) for "* ]]
  [[ "$output" == *"waiting for the test slot: "*"held by foo/elsewhere item x"* ]]
  rm -rf "$SLOT"
  wait "${HOLDERS[0]}"
  grep -qx ran "$EV"
  grep -qx 'slot_wait=' "$FI_AF_ST/running/$ID"
}

@test "slot: status says nothing about a free or an abandoned slot" {
  run "$FI_BIN" autofix status
  [[ "$output" != *"Test slot"* ]]
  fake_slot "$(dead_pid)" 1
  run "$FI_BIN" autofix status
  [[ "$output" != *"Test slot"* ]]
}

@test "slot: cancelling a waiting item stops the wait and runs nothing" {
  fake_slot $$
  running_item
  ( rc=0; fi_af_run_tests "$REPO" "echo ran >>'$EV'" "$TMP/a.log" || rc=$?; echo "$rc" >"$TMP/rc" ) 2>/dev/null 3>&- &
  HOLDERS+=("$!")
  wait_until "grep -q '^slot_wait=[0-9]' '$FI_AF_ST/running/$ID'"
  "$FI_BIN" autofix cancel "$ID"
  wait "${HOLDERS[0]}"
  [ "$(cat "$TMP/rc")" -eq 75 ]
  [ ! -s "$EV" ]
  grep -q 'already finished; the test command was not run' "$TMP/a.log"
  grep -qx 'token=fake.1' "$SLOT/owner"
}

@test "slot: base tests cancelled while waiting leave no red-base memo" {
  fake_slot $$
  running_item
  AFI_wt="$REPO" AFI_base=main AFI_base_sha="$(git rev-parse HEAD)"
  ( fi_af_base_tests "$ID" >/dev/null 2>&1 || printf '%s' "$FI_AF_BASE_WHY" >"$TMP/why" ) 3>&- &
  HOLDERS+=("$!")
  wait_until "grep -q '^slot_wait=[0-9]' '$FI_AF_ST/running/$ID'"
  mv "$FI_AF_ST/running/$ID" "$FI_AF_ST/done/$ID"
  wait "${HOLDERS[0]}"
  [ "$(cat "$TMP/why")" = "finished while waiting for the test slot" ]
  [ -z "$(ls "$FI_AF_ST"/base-red* 2>/dev/null)" ]
  [ ! -d "$FOUND_ISSUES_STATE_DIR/autofix/ready" ]
}

@test "slot: autofix cancel of a running run releases the slot it held" {
  fi_use_standins
  git config found-issues.autofix.testCommand "echo start >>'$EV'; sleep 60"
  queue_item
  ( exec "$FI_BIN" autofix run "$ID" --engine claude ) >"$TMP/run.out" 2>&1 3>&- &
  HOLDERS+=("$!")
  wait_until "grep -q start '$EV'"
  grep -qx "item=$ID" "$SLOT/owner"
  "$FI_BIN" autofix cancel "$ID"
  [ ! -d "$SLOT" ]
}

@test "slot: cancel drops the slot of a run that was killed holding it" {
  running_item
  fake_slot "$(dead_pid)" 1 dead.1 "$ID"
  "$FI_BIN" autofix cancel "$ID"
  [ ! -d "$SLOT" ]
}

@test "slot: cancel still finishes the item when another waiter is breaking the slot" {
  running_item
  fake_slot "$(dead_pid)" 1 dead.1 "$ID"
  mkdir "$SLOT.break"
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  [ -f "$FI_AF_ST/done/$ID" ]
  [ ! -f "$FI_AF_ST/running/$ID" ]
}

# A stand-in nice that records its arguments, then runs the rest.
shim_nice() {
  mkdir -p "$TMP/shim"
  printf '#!/bin/sh\nprintf "%%s %%s\\n" "$1" "$2" >>"%s/nice.args"\nshift 2\nexec "$@"\n' "$TMP" >"$TMP/shim/nice"
  chmod +x "$TMP/shim/nice"
  export PATH="$TMP/shim:$PATH"
}

@test "niceness: every child runs under nice -n 10 by default" {
  shim_nice
  fi_af_child "$TMP/o" "$TMP/e" "$REPO" sh -c 'echo "niced=$FOUND_ISSUES_NICED"'
  [ "$(cat "$TMP/nice.args")" = "-n 10" ]
  [ "$(cat "$TMP/o")" = "niced=10" ]
  fi_af_run_tests "$REPO" 'true' "$TMP/a.log"
  [ "$(grep -c '^-n 10$' "$TMP/nice.args")" -eq 2 ]
}

@test "niceness: the setting changes it and 0 turns it off" {
  shim_nice
  git config found-issues.autofix.niceness 5
  fi_af_child "$TMP/o" "$TMP/e" "$REPO" true
  [ "$(cat "$TMP/nice.args")" = "-n 5" ]
  : >"$TMP/nice.args"
  git config found-issues.autofix.niceness 0
  fi_af_child "$TMP/o" "$TMP/e" "$REPO" true
  [ ! -s "$TMP/nice.args" ]
}

@test "niceness: a run inside a niced child is not lowered twice" {
  shim_nice
  FOUND_ISSUES_NICED=10 fi_af_child "$TMP/o" "$TMP/e" "$REPO" true
  [ ! -e "$TMP/nice.args" ]
  FOUND_ISSUES_NICED=4 fi_af_child "$TMP/o" "$TMP/e" "$REPO" true
  [ "$(cat "$TMP/nice.args")" = "-n 6" ]
}

@test "niceness: skipped when nice is missing" {
  shim_nice
  _fi_af_have_nice() { return 1; }
  fi_af_child "$TMP/o" "$TMP/e" "$REPO" sh -c 'echo ran'
  [ "$(cat "$TMP/o")" = ran ]
  [ ! -e "$TMP/nice.args" ]
}

@test "niceness: a bad value warns and uses 10" {
  git config found-issues.autofix.niceness high
  fi_af_nice_prefix "$REPO" 2>"$TMP/err"
  [ "${FI_AF_NICE[*]}" = "nice -n 10" ]
  grep -q 'niceness=high is not 0 to 19' "$TMP/err"
}

@test "niceness: the real test command has a lower priority" {
  command -v nice >/dev/null 2>&1 || skip "no nice here"
  mine="$(ps -o ni= -p $$ 2>/dev/null | tr -d ' ')"
  [[ "$mine" =~ ^-?[0-9]+$ ]] || skip "ps prints no niceness here"
  (( mine < 19 )) || skip "already at the lowest priority"
  fi_af_run_tests "$REPO" 'ps -o ni= -p $$' "$TMP/a.log"
  [ "$(tr -d ' ' <"$TMP/a.log")" -gt "$mine" ]
}

@test "slot config: testSlot and niceness are listed, validated and set" {
  run "$FI_BIN" config
  [[ "$output" == *"found-issues.autofix.testSlot "*"true"*"(default)"* ]]
  [[ "$output" == *"found-issues.autofix.niceness "*"10"*"(default)"* ]]
  run "$FI_BIN" config autofix.testSlot off
  [ "$status" -eq 0 ]
  [ "$(git config --get found-issues.autofix.testSlot)" = false ]
  run "$FI_BIN" config autofix.niceness 0
  [ "$status" -eq 0 ]
  run "$FI_BIN" config autofix.niceness 20
  [ "$status" -eq 2 ]
  [[ "$output" == *"takes 0 (off) to 19"* ]]
}
