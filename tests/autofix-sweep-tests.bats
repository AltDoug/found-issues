#!/usr/bin/env bats

load 'helpers'
load 'autofix-helpers'

setup() {
  fi_setup_tmp
  fi_af_sweep_fixture 5
  fi_use_standins
  export TEST_TRACE="$TMP/test.trace"
  export GH_MOCK_TRACE="$TMP/gh.trace" GH_MOCK_PR_CREATE_URL=https://github.com/foo/bar/pull/9
  export GH_MOCK_PR_VIEW=$'9\t{"number":9,"state":"OPEN","statusCheckRollup":[]}'
  : > "$GH_MOCK_TRACE"
  "$FI_BIN" config autofix.sweepTestCommand 'printf "focused\n" >> "$TEST_TRACE"; sh test.sh'
  git config found-issues.autofix.testCommand 'printf "full\n" >> "$TEST_TRACE"; sh test.sh'
  source "$FI_BIN"
  run fi_af_sweep_check
  SID="${output#AUTOFIX-SWEEP-DUE }"
  [[ "$SID" =~ ^[0-9]{8}-[0-9]{6}-[0-9]{5}$ ]]
  ST="$FOUND_ISSUES_STATE_DIR/autofix/foo__bar"
  WT="$REPO/.claude/worktrees/fi-sweep-$SID"
}

teardown() { fi_teardown_tmp; }

fix_first() {
  "$FI_BIN" autofix claim "$SID"
  "$FI_BIN" autofix next "$SID"
  printf 'f1() { echo "$1"; }\n' > "$WT/src/f1.sh"
  mkdir -p "$WT/tests"
  printf '[ "$(f1 2)" = 2 ]\n' > "$WT/tests/t_f1.sh"
}

@test "focused sweep A: five entry runs between two full suites" {
  export FI_STANDIN_EDIT='for f in src/f*.sh; do case "$FI_STANDIN_PROMPT" in *"$f:1"*) printf "# patch\n" >> "$f";; esac; done'
  run "$FI_BIN" autofix run "$SID" --engine claude
  [ "$status" -eq 0 ]
  grep '^result=shipped: PR #9, 5 fixed' "$ST/done/$SID"
  [ "$(cat "$TEST_TRACE")" = $'full\nfocused\nfocused\nfocused\nfocused\nfocused\nfull' ]
  [ "$(grep -c '^pr create' "$GH_MOCK_TRACE")" -eq 1 ]
}

@test "focused sweep B: full suite red on an approved batch blocks publication" {
  git config found-issues.autofix.testCommand 'printf "full\n" >> "$TEST_TRACE"; ! test -f tests/t_f1.sh'
  fix_first
  run "$FI_BIN" autofix test "$SID"
  [ "$status" -eq 0 ]
  run "$FI_BIN" autofix verify "$SID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"approved and committed"* ]]
  run "$FI_BIN" autofix ship "$SID"
  [ "$status" -eq 1 ]
  [[ "$output" == *"tests fail at ship"* ]]
  [ "$(cat "$TEST_TRACE")" = $'full\nfocused\nfocused\nfull\nfull' ]
  run grep -c '^pr create' "$GH_MOCK_TRACE"
  [ "$status" -eq 1 ]
  run git -C "$TMP/remote.git" show-ref --verify --quiet "refs/heads/fi/sweep/${SID%%-*}-${SID##*-}"
  [ "$status" -eq 1 ]
}

@test "focused sweep B: mid-batch command edits are refused before execution" {
  fix_first
  git config found-issues.autofix.sweepTestCommand 'printf "unexpected\n" >> "$TEST_TRACE"'
  run "$FI_BIN" autofix verify "$SID"
  [ "$status" -eq 2 ]
  [[ "$output" == *"sweep test commands changed since claim"* ]]
  git config found-issues.autofix.sweepTestCommand 'printf "focused\n" >> "$TEST_TRACE"; sh test.sh'
  run "$FI_BIN" autofix verify "$SID"
  [ "$status" -eq 0 ]
  git config found-issues.autofix.testCommand 'printf "unexpected\n" >> "$TEST_TRACE"'
  run "$FI_BIN" autofix ship "$SID"
  [ "$status" -eq 1 ]
  [[ "$output" == *"sweep test commands changed since claim"* ]]
  [ "$(cat "$TEST_TRACE")" = $'full\nfocused' ]
  run grep -c '^pr create' "$GH_MOCK_TRACE"
  [ "$status" -eq 1 ]
}

@test "focused sweep B: repo files included from git config cannot opt in" {
  git config --unset found-issues.autofix.sweepTestCommand
  printf '[found-issues "autofix"]\n  sweepTestCommand = false\n' > "$REPO/sweep.gitconfig"
  git config include.path "$REPO/sweep.gitconfig"
  fix_first
  run "$FI_BIN" autofix verify "$SID"
  [ "$status" -eq 0 ]
  [ "$(cat "$TEST_TRACE")" = $'full\nfull' ]
}

@test "focused sweep watcher: full suite red after a merge update leaves PR head unchanged" {
  git config found-issues.autofix.testCommand 'printf "full\n" >> "$TEST_TRACE"; ! test -f combined.failure'
  fix_first
  "$FI_BIN" autofix verify "$SID"
  "$FI_BIN" autofix ship "$SID"
  local branch="fi/sweep/${SID%%-*}-${SID##*-}" before
  before="$(git -C "$TMP/remote.git" rev-parse "$branch")"
  touch combined.failure
  git add combined.failure
  git commit -qm 'new landing branch commit'
  git push -q origin main
  run _fi_af_mwg_unconflict 9 foo/bar main "$branch"
  [ "$status" -eq 1 ]
  [[ "$output" == *"the tests fail on the rebuild"* ]]
  [ "$(git -C "$TMP/remote.git" rev-parse "$branch")" = "$before" ]
  [ "$(cat "$TEST_TRACE")" = $'full\nfocused\nfull\nfull\nfull' ]
}

@test "focused sweep A: a red full baseline stops before the fixer" {
  git config found-issues.autofix.testCommand 'printf "full\n" >> "$TEST_TRACE"; false'
  run "$FI_BIN" autofix run "$SID" --engine claude
  [ "$status" -eq 0 ]
  grep '^result=stale: tests fail at base' "$ST/done/$SID"
  [ "$(cat "$TEST_TRACE")" = $'full\nfull' ]
  [ ! -s "$FI_STANDIN_TRACE" ]
  run grep -c '^pr create' "$GH_MOCK_TRACE"
  [ "$status" -eq 1 ]
}

@test "focused sweep: different failures on two baseline runs still stop the batch" {
  git config found-issues.autofix.testCommand 'if test -s "$TEST_TRACE"; then echo "not ok 1 bar"; else echo "not ok 1 foo"; fi; echo full >> "$TEST_TRACE"; false'
  run "$FI_BIN" autofix claim "$SID"
  [ "$status" -eq 5 ]
  grep -q 'focused sweep needs a passing full baseline' "$ST/done/$SID"
  [ "$(cat "$TEST_TRACE")" = $'full\nfull' ]
  [ ! -s "$FI_STANDIN_TRACE" ]
}
