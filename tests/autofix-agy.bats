#!/usr/bin/env bats
load 'helpers'
load 'autofix-helpers'

setup() {
  fi_setup_tmp; fi_af_fixture; fi_use_standins
  export GH_MOCK_TRACE="$TMP/gh.trace"
  export GH_MOCK_PR_VIEW=$'7\t{"number":7,"state":"OPEN","statusCheckRollup":[]}'
  fi_af_queue_fixture
  # Keep these tests offline even on a host with an authenticated agy.
  cat > "$TMP/agy" <<'SH'
#!/usr/bin/env bash
set -eu
[[ "$FOUND_ISSUES_AUTOFIX_CHILD" = 1 ]]
printf '%s\n' "$*" >> "$FI_STANDIN_TRACE"
case "${!#}" in
  *'found-issues classifier'*) response='{"tags":[],"wake":[]}' ;;
  *'strict reviewer'*) response='{"approve":true,"reason":"ok"}' ;;
  *) printf 'add() { echo $(( $1 + $2 )); }\n' >src/calc.sh; response='FI-RESULT: fixed' ;;
esac
if [[ "${AGY_UNMETERED:-}" == yes ]]; then
  jq -cn --arg r "$response" '{status:"SUCCESS",response:$r}'
  exit 0
fi
jq -cn --arg r "$response" '{status:"SUCCESS",response:$r,usage:{total_tokens:1024}}'
if [[ "$response" == 'FI-RESULT: fixed' ]]; then exit "${AGY_RC:-0}"; fi
SH
  chmod +x "$TMP/agy"
  export PATH="$TMP:$PATH"
}
teardown() { fi_teardown_tmp; }

@test "agy: calling harness selects Gemini even with inherited agent variables" {
  AGENT_HARNESS=antigravity CLAUDECODE=1 CODEX_THREAD_ID=x run fi_af_engine
  [ "$output" = agy ]
  ANTIGRAVITY_CONVERSATION_ID=abc run fi_af_engine
  [ "$output" = agy ]
  "$FI_BIN" config autofix.engine codex
  AGENT_HARNESS=antigravity run fi_af_engine
  [ "$output" = codex ]
}

@test "agy: spot goes through fixer, tests and separate Gemini verdict with usage" {
  "$FI_BIN" config autofix.engine agy
  "$FI_BIN" config autofix.agyModel gemini-4-neon-low
  run "$FI_BIN" autofix run "$ID" --engine agy
  [ "$status" -eq 0 ]
  grep -q '^result=shipped: PR #7' "$FI_AF_ST/done/$ID"
  grep -qx 'engine=agy' "$FI_AF_ST/done/$ID"
  grep -qx 'tokens=2048' "$FI_AF_ST/done/$ID"
  grep -q -- '--model gemini-4-neon-low' "$FI_STANDIN_TRACE"
  grep -q -- '--model gemini-4-carbon-high' "$FI_STANDIN_TRACE"
}

@test "agy: read-only roles deny all writes, commands, MCP and web" {
  AFI_wt="$REPO"
  for role in classifier verifier fixer; do
    fi_af_agy_cmd "$role" "fixture"
    [ "${FI_AF_CMD[0]}" = agy ]
    printf '%s\n' "${FI_AF_CMD[@]}" >"$TMP/argv"
    grep -qx -- '--sandbox' "$TMP/argv"
    ! grep -q 'dangerously' "$TMP/argv" || false
    settings="$(awk '/^--settings$/{getline; print}' "$TMP/argv")"
    jq -e --arg role "$role" '.permissions.deny | contains(["command(*)","read_url(*)","execute_url(*)","download_url(*)","mcp(*)"]) and (contains(["write_file(*)"]) == ($role != "fixer"))' <<<"$settings"
  done
}

@test "agy: failed, ambiguous or unmetered replies cannot supply approval" {
  for msg in '{"status":"ERROR","response":"yes","error":"quota"}' '{"status":"SUCCESS","response":"yes"}' 'bad' '{} {}'; do
    printf '%s\n' "$msg" >"$TMP/out"
    fi_af_collect agy "$TMP/out" ""
    [ -n "$FI_AF_ENGINE_ERR" ]
    [ -z "$FI_AF_TEXT" ]
  done
}

@test "agy: a nonzero process cannot approve even with a success envelope" {
  export AGY_RC=1
  run "$FI_BIN" autofix run "$ID" --engine agy
  [ "$status" -eq 7 ]
  [ -f "$QITEM" ]
  ! grep -q 'strict reviewer' "$FI_STANDIN_TRACE" || false
  ! grep -q 'pr create' "$GH_MOCK_TRACE" || false
}

@test "agy: token cap stops the next paid turn with no PR" {
  "$FI_BIN" config autofix.agyRunTokens 1024
  run "$FI_BIN" autofix run "$ID" --engine agy
  grep -q 'run budget spent' "$FI_AF_ST/done/$ID"
  ! grep -q 'strict reviewer' "$FI_STANDIN_TRACE" || false
  ! grep -q 'pr create' "$GH_MOCK_TRACE" || false
}

queue_agy_sweep() {
  # Use an untagged entry and a one-call budget. An incorrect fallback would
  # spend another provider's allowance and start a fixer.
  rm "$QITEM"
  git config found-issues.autofix.sweepThreshold 1
  git config found-issues.autofix.agySweepTokens 1024
  printf -- '- [open] 2026-10-01 src/calc.sh:2 — another symptom\n' >> docs/found-issues.md
  git add docs/found-issues.md && git commit -qm ledger && git push -q origin main
  run fi_af_sweep_check
  SID="${output#AUTOFIX-SWEEP-DUE }"
  [[ "$SID" =~ ^[0-9]{8}-[0-9]{6}-[0-9]{5}$ ]]
}

@test "agy: unmetered edit cannot trigger a second paid call" {
  export AGY_UNMETERED=yes
  git config found-issues.autofix.agyRunTokens 1
  run "$FI_BIN" autofix run "$ID" --engine agy
  [ "$status" -eq 7 ]
  ! grep -q 'strict reviewer' "$FI_STANDIN_TRACE" || false
}

@test "agy: unmetered classification stops before running fixers" {
  queue_agy_sweep
  export AGY_UNMETERED=yes
  run "$FI_BIN" autofix run "$SID" --engine agy
  grep -q 'classifier error' "$FI_AF_ST/done/$SID"
  ! grep -q 'found-issues auto-fixer' "$FI_STANDIN_TRACE" || false
}

@test "agy: explicit sweep engine also controls classifier before the first fix" {
  queue_agy_sweep
  run "$FI_BIN" autofix run "$SID" --engine agy
  grep -q 'found-issues classifier' "$FI_STANDIN_TRACE"
  grep -q -- '--model gemini-4-neon-medium' "$FI_STANDIN_TRACE"
  ! grep -Eq '^(claude|codex)|found-issues auto-fixer' "$FI_STANDIN_TRACE" || false
  grep -qx 'tokens=1024' "$FI_AF_ST/done/$SID"
}

@test "agy: structured verdict is read and a malformed model id is refused" {
  run "$FI_BIN" config autofix.agyModel --bad
  [ "$status" -ne 0 ]
  printf '%s\n' '{"status":"SUCCESS","structured_output":{"approve":true,"reason":"ok"},"usage":{"total_tokens":73}}' >"$TMP/out"
  fi_af_collect agy "$TMP/out" ""
  fi_af_parse_verdict "$FI_AF_TEXT"
  [ "$FI_AF_APPROVE" = true ]
  [ "$FI_AF_CHILD_TOKENS" = 73 ]
}

@test "agy: drain respects later pinned classifier and records it even with no fixes" {
  printf -- '- [open] 2026-10-01 src/unlisted.sh:1 — unknown\n' >> docs/found-issues.md
  git add docs/found-issues.md && git commit -qm ledger && git push -q origin main
  fi_af_new_id; SID="$FI_AF_ID"
  fi_af_item_write "$FI_AF_ST/queue/$SID" "id=$SID" kind=sweep "root=$REPO" slug=foo/bar loc=sweep \
    engine=codex engine_q=codex "queued=2099-01-01T00:00:00" crashes=0
  run "$FI_BIN" autofix run "$ID" --engine agy
  [ "$status" -eq 0 ]
  grep -q '^codex' "$FI_STANDIN_TRACE"
  grep -qx 'engine=codex' "$FI_AF_ST/done/$SID"
  grep -qx 'tokens=1500' "$FI_AF_ST/done/$SID"
}
