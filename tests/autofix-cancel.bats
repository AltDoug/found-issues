#!/usr/bin/env bats
# autofix cancel (spec §8; phase 5 ruling 6).

load 'helpers'
load 'autofix-helpers'

setup() {
  fi_setup_tmp; fi_af_fixture; fi_use_standins; fi_af_queue_fixture
  ST="$FI_AF_ST"
  export GH_MOCK_TRACE="$TMP/gh.trace"
  # Sleep lengths unique to this test process, so the teardown below kills
  # only this test's sleeps, never those of a test running beside it.
  NAP_ENGINE="9${$}3" NAP_FOREIGN="9${$}4"
}
# A failing cancel must not leave the stand-in sleeping for an hour.
teardown() { pkill -f "^sleep (${NAP_ENGINE}|${NAP_FOREIGN})\$" 2>/dev/null || true; fi_teardown_tmp; }

# The engine child's group, once it runs: claim's base test run (3.2.1) has
# its own, already finished, child group first.
wait_engine() {
  cpgid=""
  for _ in $(seq 1 60); do
    if grep -q '^claude' "$FI_STANDIN_TRACE" 2>/dev/null; then
      cpgid="$(sed -n 's/^cpgid=//p' "$ST/running/$ID" 2>/dev/null)"
      [ -n "$cpgid" ] && kill -0 -- "-$cpgid" 2>/dev/null && return 0
    fi
    sleep 0.25
  done
}

@test "autofix cancel: a queued item is retired and the ledger is untouched" {
  before="$(cat docs/found-issues.md)"
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  grep -q '^result=cancelled: ' "$ST/done/$ID"
  [ "$(cat docs/found-issues.md)" = "$before" ]
}

@test "autofix cancel: a B-claimed item loses its worktree and the lock" {
  wt="$("$FI_BIN" autofix claim "$ID")"
  [ -d "$wt" ]
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  [ ! -d "$wt" ]
  [ ! -d "$ST/lock" ]
  run "$FI_BIN" autofix brief "$ID"
  [ "$status" -ne 0 ]
}

# Operator decision 2026-10-11 (ledger lib/autofix-status.sh:79): a cancel
# keeps a running item's unshipped commits, like the 3.8.2 reap.
@test "autofix cancel: a claimed item's commits past its base are kept on fi/rescued/<id>" {
  wt="$("$FI_BIN" autofix claim "$ID")"
  br="$(sed -n 's/^branch=//p' "$ST/running/$ID")"
  [ -n "$br" ]
  sed -i.bak 's/ - / + /' "$wt/src/calc.sh"; rm -f "$wt/src/calc.sh.bak"
  git -C "$wt" commit -qam "fix: add subtracts"
  sha="$(git -C "$wt" rev-parse HEAD)"
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"Its commits are kept on branch fi/rescued/$ID"* ]]
  [ ! -d "$wt" ]
  [ "$(git rev-parse "refs/heads/fi/rescued/$ID")" = "$sha" ]
  [ -z "$(git branch --list "$br")" ]
  grep -q "^rescued=fi/rescued/$ID$" "$ST/done/$ID"
  grep -q '^result=cancelled: .*commits kept on fi/rescued/' "$ST/done/$ID"
  run "$FI_BIN" autofix status
  [[ "$output" == *"commits kept on local branch fi/rescued/$ID"* ]]
}

@test "autofix cancel: a claimed item with no commits of its own still drops its branch" {
  wt="$("$FI_BIN" autofix claim "$ID")"
  br="$(sed -n 's/^branch=//p' "$ST/running/$ID")"
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" != *"kept on branch"* ]]
  [ -z "$(git branch --list "$br")" ]
  [ -z "$(git branch --list "fi/rescued/*")" ]
  ! grep -q '^rescued=' "$ST/done/$ID" || false
}

@test "autofix cancel: an A run and its engine child are stopped" {
  export FI_STANDIN_SLEEP="$NAP_ENGINE"
  "$FI_BIN" autofix run "$ID" --engine claude >/dev/null 2>&1 &
  rpid=$!
  wait_engine
  [ -n "$cpgid" ]
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  wait "$rpid" || true
  ! kill -0 "$rpid" 2>/dev/null || false
  ! kill -0 -- "-$cpgid" 2>/dev/null || false
  grep -q '^result=cancelled: ' "$ST/done/$ID"
  ! grep -q 'autofix-failed' docs/found-issues.md || false
}

@test "autofix cancel: of a done item exits 1 and leaves its result" {
  "$FI_BIN" autofix cancel "$ID" >/dev/null
  cp "$ST/done/$ID" "$TMP/before"
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 1 ]
  [[ "$output" == *"already finished"* ]]
  cmp -s "$TMP/before" "$ST/done/$ID"
}

@test "autofix cancel: a pid that is not an autofix run is never signalled" {
  sleep "$NAP_FOREIGN" & spid=$!
  wt="$("$FI_BIN" autofix claim "$ID")"
  printf 'pid=%s\n' "$spid" >>"$ST/running/$ID"
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 0 ]
  kill -0 "$spid"
  kill "$spid"
}

@test "autofix cancel: a stale running item never signals the run that moved on" {
  export FI_STANDIN_SLEEP="$NAP_ENGINE"
  "$FI_BIN" autofix run "$ID" --engine claude >/dev/null 2>&1 &
  rpid=$!
  wait_engine
  [ -n "$cpgid" ]
  # An item the drain already left: same run pid and engine group, no lock.
  sed -e 's/^id=.*/id=stale1/' -e '/^wt=/d' -e '/^branch=/d' "$ST/running/$ID" > "$ST/running/stale1"
  run "$FI_BIN" autofix cancel stale1
  [ "$status" -eq 0 ]
  kill -0 "$rpid"
  kill -0 -- "-$cpgid"
  [ -f "$ST/running/$ID" ]
  grep -q '^result=cancelled: ' "$ST/done/stale1"
  "$FI_BIN" autofix cancel "$ID" >/dev/null
  wait "$rpid" || true
}

@test "autofix cancel: an item whose PR is already open is refused and names it" {
  "$FI_BIN" autofix claim "$ID" >/dev/null
  fi_af_item_set "$ST/running/$ID" pr 42
  run "$FI_BIN" autofix cancel "$ID"
  [ "$status" -eq 1 ]
  [[ "$output" == *"PR #42"* ]]
  [ -f "$ST/running/$ID" ]
}

@test "autofix run: the PR number is on the item before the PR is handed to the merge watcher" {
  # Hand-off (fi_af_spawn) is detached, so the item cannot be read at that
  # instant; the spawn is made to stop here, with the item as it is then.
  mkdir -p "$TMP/wrap"
  cat > "$TMP/wrap/gh" <<SH
#!/usr/bin/env bash
if [[ "\$1 \$2" == "pr view" && ! -e "$TMP/at-merge" ]]; then
  cp "$ST/running/$ID" "$TMP/at-merge" 2>/dev/null || cp "$ST/done/$ID" "$TMP/at-merge" 2>/dev/null || :
fi
exec "$TEST_REPO_ROOT/tests/bin-shims/gh" "\$@"
SH
  chmod +x "$TMP/wrap/gh"
  export GH_MOCK_PR_VIEW=$'7\t{"number":7,"state":"OPEN","statusCheckRollup":[]}'
  export FI_STANDIN_EDIT="sed -i.bak 's/ - / + /' src/calc.sh && rm -f src/calc.sh.bak"
  PATH="$TMP/wrap:$PATH" run "$FI_BIN" autofix run "$ID" --engine claude
  [ "$status" -eq 0 ]
  # the log line for the open PR precedes the line for the hand-off
  [ "$(grep -n 'opened PR #7' "$FI_AF_RUNS/$ID.log" | head -1 | cut -d: -f1)" -lt "$(grep -n 'merge: merge-when-green' "$FI_AF_RUNS/$ID.log" | head -1 | cut -d: -f1)" ]
  for _ in $(seq 1 40); do [ -s "$TMP/at-merge" ] && break; sleep 0.25; done
  grep -q '^pr=7$' "$TMP/at-merge"
}

@test "autofix cancel: a claim landing mid-cancel is cancelled as a claimed item" {
  # The race: a claim moves the item between cancel's queued check and its
  # move. Fired from whichever of the two cancel reaches first.
  race() {
    [[ -n "${RACED:-}" ]] && return 0
    RACED=1
    "$FI_BIN" autofix claim "$ID" > "$TMP/wt"
  }
  eval "orig_item_read() $(declare -f fi_af_item_read | tail -n +2)"
  fi_af_item_read() { [[ "$1" == "$QITEM" ]] && race; orig_item_read "$@"; }
  mv() { [[ "$1" == "$QITEM" ]] && race; command mv "$@"; }
  run fi_af_cancel "$ID"
  [ "$status" -eq 0 ]
  wt="$(cat "$TMP/wt")"
  [ -n "$wt" ]
  grep -q '^result=cancelled: ' "$ST/done/$ID"
  [ ! -d "$wt" ]
  [ ! -d "$ST/lock" ]
}

@test "autofix claim: an item cancelled during the claim never leaves the lock behind" {
  # Cancel moves the queue file away while the claim holds the lock and is
  # checking eligibility; the claim's stale retire then finds no file.
  fi_af_eligible() { command mv "$QITEM" "$ST/done/$ID"; FI_AF_WHY="gone"; return 1; }
  run fi_af_claim "$ID"
  [ "$status" -eq 5 ]
  [ ! -d "$ST/lock" ]
}

@test "autofix status: a crash requeue forgets the PR number of the dead run" {
  "$FI_BIN" autofix claim "$ID" >/dev/null
  sed -i.bak 's/^pid=.*/pid=999999/' "$ST/running/$ID" && rm -f "$ST/running/$ID.bak"
  fi_af_item_set "$ST/running/$ID" pr 42
  "$FI_BIN" autofix status >/dev/null
  [ -f "$ST/queue/$ID" ]
  ! grep -q '^pr=42' "$ST/queue/$ID" || false
}
