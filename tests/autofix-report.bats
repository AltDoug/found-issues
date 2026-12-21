#!/usr/bin/env bats

load 'helpers'

setup() {
  fi_setup_tmp
  export PATH="$TEST_REPO_ROOT/tests/bin-shims:$PATH" GH_MOCK_TRACE="$TMP/gh.trace"
  git init -q
  git remote add origin https://github.com/foo/bar.git
  export FOUND_ISSUES_STATE_DIR="$TMP/state"
  export FOUND_ISSUES_AUTOFIX=off
  report_state="$FOUND_ISSUES_STATE_DIR/autofix"
  merge_log="$FOUND_ISSUES_CACHE_DIR/autofix/foo__bar/runs/spawn.log"
  now="$(date +%s)"
}

teardown() { fi_teardown_tmp; }

record() {
  local slug="$1" id="$2"
  shift 2
  local done="$report_state/${slug//\//__}/done"
  mkdir -p "$done"
  printf '%s\n' "id=$id" "slug=$slug" "finished=$now" "$@" > "$done/$id"
}

@test "autofix report: uses complete records and exact repo-scoped merge evidence" {
  mkdir -p "${merge_log%/*}"
  printf 'merged PR #7\nwaiting: merged PR #8\nmerged PR #90\nmerged PR #7\n' > "$merge_log"
  record foo/bar a 'result=shipped: PR #7, merge merge-when-green' pr=7 cost=0.1250 tokens=12
  record foo/bar b 'result=shipped: PR #8, merge auto' cost=0.3750 tokens=88
  record foo/bar c 'result=shipped: PR #9, merge auto'
  record foo/bar d 'result=stale: entry already has a fix reference'
  record foo/bar e 'result=stale: tests fail at base'
  record foo/bar f 'result=failed: crashed'
  record foo/bar g 'result=failed: message mentions PR #7'
  record foo/bar h 'result=cancelled: by autofix cancel'
  record foo/bar i 'result=stale: queued 2026-12-18 and never launched'
  record foo/bar j 'result=failed: future' "finished=$((now + 86400))"
  record foo/baz a 'result=shipped: PR #7, merge auto'

  run "$FI_BIN" autofix report --all --days 30
  [ "$status" -eq 0 ]
  [[ "$output" == *'foo/bar: 9 completed, 0 merged, 3 unverified, 1 obsolete, 1 base test blocked, 0 other'* ]]
  [[ "$output" == *'2 failed, 1 cancelled, 1 never launched'* ]]
  [[ "$output" == *'foo/baz: 1 completed, 0 merged, 1 unverified'* ]]
  [ ! -s "$GH_MOCK_TRACE" ]
  [[ "$output" == *'Recorded usage: $0.5000 and 100 tokens'* ]]
}

@test "autofix report: filters finish time and reads in repos with autofix off" {
  record foo/bar a 'result=stale: base tests timed out after 40 min'
  record foo/bar b 'result=stale: tests fail at base' "finished=$((now - 2*86400))"
  record foo/bar c 'result=stale: tests fail at base' finished=invalid
  record foo/baz a 'result=stale: tests fail at base'

  run "$FI_BIN" autofix report --days 1
  [ "$status" -eq 0 ]
  [[ "$output" == *'foo/bar: 1 completed, 0 merged, 0 unverified, 0 obsolete, 1 base test blocked, 0 other'* ]]
  [[ "$output" == *'Next: run found-issues autofix ready'* ]]
  [[ "$output" != *'foo/baz'* ]]
  [[ "$output" != *'PR #'* ]]
  [ ! -e "$report_state/foo__bar/queue" ]
  [ ! -e "$FOUND_ISSUES_CACHE_DIR" ]
}

@test "autofix report: durable receipts match the exact repository and PR" {
  local receipts="$report_state/foo__bar/merged"
  mkdir -p "$receipts"
  printf 'foo/bar#7\n' > "$receipts/7"
  printf 'foo/baz#8\n' > "$receipts/8"
  printf 'foo/bar#90\n' > "$receipts/9"
  record foo/bar a 'result=shipped: PR #7, merge merge-when-green' pr=7
  record foo/bar b 'result=shipped: PR #8, merge merge-when-green' pr=8
  record foo/bar c 'result=shipped: PR #9, merge merge-when-green' pr=9

  run "$FI_BIN" autofix report
  [ "$status" -eq 0 ]
  [[ "$output" == *'foo/bar: 3 completed, 1 merged, 2 unverified'* ]]
}

@test "autofix report: handles empty state without creating it and rejects invalid days" {
  run "$FI_BIN" autofix report --all
  [ "$status" -eq 0 ]
  [[ "$output" == *'No completed auto-fix runs'* ]]
  [ ! -e "$FOUND_ISSUES_STATE_DIR" ]

  run "$FI_BIN" autofix report --days 99999999999999999999
  [ "$status" -eq 2 ]
  [[ "$output" == *'--days must be an integer from 1 to 3650'* ]]
}

@test "autofix report: check-prs separates merged, open, closed and unavailable" {
  record foo/bar a 'result=shipped: PR #7, merge auto' kind=sweep fixed=3
  record foo/bar b 'result=shipped: PR #8, merge auto'
  record foo/bar c 'result=shipped: PR #9, merge auto'
  record foo/bar d 'result=shipped: PR #10, merge auto'
  export GH_MOCK_PR_VIEW=$'7\t{"state":"MERGED"}\n8\t{"state":"CLOSED"}\n9\t{"state":"OPEN"}'
  run "$FI_BIN" autofix report --check-prs
  [ "$status" -eq 0 ]
  [[ "$output" == *'4 completed, 1 merged, 1 unverified'* ]]
  [[ "$output" == *'3 fixes in merged PRs, 1 open, 1 closed without merge'* ]]
  grep -q '^pr view 7 --repo foo/bar --json state --jq .state$' "$GH_MOCK_TRACE"
  [ ! -e "$report_state/foo__bar/merged" ]
}
