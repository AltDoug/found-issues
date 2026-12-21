#!/usr/bin/env bats

load 'helpers'
load 'autofix-helpers'

setup() {
  fi_setup_tmp; fi_af_fixture; fi_use_standins; fi_af_queue_fixture
  export FOUND_ISSUES_AUTOFIX_SLOT_POLL_SECS=1
  SLOT="$FOUND_ISSUES_STATE_DIR/autofix/test-slot"
  RUN_PID=""
}

teardown() {
  : >"$TMP/go"
  if [[ -n "$RUN_PID" ]]; then wait "$RUN_PID" 2>/dev/null || true; fi
  fi_teardown_tmp
}

wait_for_marker() {
  local file="$1" pattern="$2" n=0
  until grep -Eq "$pattern" "$file" 2>/dev/null; do
    sleep 0.1
    n=$((n + 1))
    (( n < 200 )) || return 1
  done
}

mark_fixture_fixed() {
  sed -i.bak 's/\[open\]/[fixed]/' docs/found-issues.md
}

assert_retired() {
  grep -Fx "result=stale: $1" "$FI_AF_ST/done/$ID"
  [ ! -e "$FI_AF_ST/lock" ]
  [ ! -e "$REPO/.claude/worktrees/fi-autofix-$ID" ]
  [ ! -s "$FI_STANDIN_TRACE" ]
}

@test "spot run skips the base suite when its entry closes during a slot wait" {
  mkdir -p "$SLOT"
  printf 'token=holder\npid=%s\nsince=%s\n' "$$" "$(date +%s)" >"$SLOT/owner"
  git config found-issues.autofix.testCommand "echo ran >>'$TMP/tests'; exit 1"
  ( exec "$FI_BIN" autofix run "$ID" --engine claude ) >"$TMP/run.log" 2>&1 3>&- &
  RUN_PID=$!
  wait_for_marker "$FI_AF_ST/running/$ID" '^slot_wait=[0-9]'
  mark_fixture_fixed
  rm "$SLOT/owner"
  rmdir "$SLOT"
  wait "$RUN_PID"
  assert_retired 'entry is no longer [open]'
  [ ! -s "$TMP/tests" ]
  [ ! -s "$FI_AF_ST/day/$(date +%Y-%m-%d).spot" ]
  [ ! -d "$SLOT" ]
  [ ! -d "$FOUND_ISSUES_STATE_DIR/autofix/ready" ]
  [ ! -e "$(fi_af_redmemo_path main)" ]
}

@test "spot run skips a red test retry when its entry closes during the first run" {
  git config found-issues.autofix.testCommand "echo ran >>'$TMP/tests'; while [ ! -f '$TMP/go' ]; do sleep 0.1; done; exit 1"
  ( exec "$FI_BIN" autofix run "$ID" --engine claude ) >"$TMP/run.log" 2>&1 3>&- &
  RUN_PID=$!
  wait_for_marker "$TMP/tests" '^ran$'
  mark_fixture_fixed
  : >"$TMP/go"
  wait "$RUN_PID"
  assert_retired 'entry is no longer [open]'
  [ "$(grep -c '^ran$' "$TMP/tests")" -eq 1 ]
  [ ! -d "$SLOT" ]
  [ ! -d "$FOUND_ISSUES_STATE_DIR/autofix/ready" ]
  [ ! -e "$(fi_af_redmemo_path main)" ]
}

@test "spot claim retires when a fix reference arrives during a passing base suite" {
  git config found-issues.autofix.testCommand "echo ran >>'$TMP/tests'; while [ ! -f '$TMP/go' ]; do sleep 0.1; done"
  ( rc=0; "$FI_BIN" autofix claim "$ID" || rc=$?; echo "$rc" >"$TMP/rc" ) >"$TMP/run.log" 2>&1 3>&- &
  RUN_PID=$!
  wait_for_marker "$TMP/tests" '^ran$'
  sed -i.bak 's/(fix: small)$/& (PR-auto: foo\/bar#8)/' docs/found-issues.md
  : >"$TMP/go"
  wait "$RUN_PID"
  [ "$(cat "$TMP/rc")" -eq 5 ]
  assert_retired 'entry already has a fix reference'
  grep -q '^- \[open\].*(PR-auto: foo/bar#8)$' docs/found-issues.md
  [ ! -d "$SLOT" ]
}

@test "spot brief retires a job when its entry closes after the claim" {
  run "$FI_BIN" autofix claim "$ID"
  [ "$status" -eq 0 ]
  mark_fixture_fixed
  run "$FI_BIN" autofix brief "$ID"
  [ "$status" -eq 5 ]
  assert_retired 'entry is no longer [open]'
}

@test "spot verify spends nothing on a reviewer when its entry closes during tests" {
  run "$FI_BIN" autofix claim "$ID"
  [ "$status" -eq 0 ]
  wt="$output"
  printf '# touched\n' >>"$wt/src/calc.sh"
  git config found-issues.autofix.testCommand "echo ran >>'$TMP/tests'; while [ ! -f '$TMP/go' ]; do sleep 0.1; done"
  ( rc=0; "$FI_BIN" autofix verify "$ID" || rc=$?; echo "$rc" >"$TMP/rc" ) >"$TMP/run.log" 2>&1 3>&- &
  RUN_PID=$!
  wait_for_marker "$TMP/tests" '^ran$'
  mark_fixture_fixed
  : >"$TMP/go"
  wait "$RUN_PID"
  [ "$(cat "$TMP/rc")" -eq 5 ]
  assert_retired 'entry is no longer [open]'
  [ ! -d "$SLOT" ]
}

@test "spot run skips a paid review when its entry closes during patch tests" {
  export FI_STANDIN_EDIT="printf '# touched\n' >> src/calc.sh"
  git config found-issues.autofix.testCommand "[ -z \"\$(git status --porcelain -- src)\" ] && exit 0; echo ran >>'$TMP/tests'; while [ ! -f '$TMP/go' ]; do sleep 0.1; done"
  ( exec "$FI_BIN" autofix run "$ID" --engine claude ) >"$TMP/run.log" 2>&1 3>&- &
  RUN_PID=$!
  wait_for_marker "$TMP/tests" '^ran$'
  mark_fixture_fixed
  : >"$TMP/go"
  wait "$RUN_PID"
  grep -Fx 'result=stale: entry is no longer [open]' "$FI_AF_ST/done/$ID"
  [ "$(grep -c '^claude' "$FI_STANDIN_TRACE")" -eq 1 ]
  [ ! -e "$FI_AF_ST/lock" ]
  [ ! -e "$REPO/.claude/worktrees/fi-autofix-$ID" ]
  [ ! -d "$SLOT" ]
}
