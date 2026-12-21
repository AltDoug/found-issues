#!/usr/bin/env bash
# Gemini through Antigravity CLI (agy). One new session per role. The
# repository's tests, git and GitHub stay with the parent process.
# https://antigravity.google/docs/cli/headless/
# https://antigravity.google/docs/permissions/?tab=cli
fi_af_agy_model() {
  local key=agyModel def=gemini-4-neon-medium model
  if [[ "$1" == verifier ]]; then key=agyVerifierModel def=gemini-4-carbon-high; fi
  model="$(fi_af_cfg "$key" "$def")"
  [[ "$model" =~ ^gemini-[A-Za-z0-9._-]+$ ]] || model="$def"
  printf '%s' "$model"
}

fi_af_agy_cmd() {
  local role="$1" prompt="$2" schema="${3:-}" deny
  deny='"command(*)","mcp(*)","read_url(*)","execute_url(*)","download_url(*)"'
  [[ "$role" == fixer ]] || deny+=',"write_file(*)"'
  FI_AF_CMD=(agy --no-server --sandbox --disable-slash-commands
    --settings "{\"permissions\":{\"deny\":[$deny]}}"
    --model "$(fi_af_agy_model "$role")" --output-format json)
  if [[ "$role" == fixer ]]; then FI_AF_CMD+=(--mode accept-edits); fi
  if [[ -n "$schema" ]]; then FI_AF_CMD+=(--json-schema "$schema"); fi
  FI_AF_CMD+=(-p "$prompt")
}

# Never accept an error envelope, multiple replies, or a failed CLI process,
# even when stdout contains a plausible verdict. Count metered failures too.
fi_af_agy_collect() {
  local out="$1" rc="$2" t
  t="$(jq -ser 'select(length == 1) | .[0].usage.total_tokens |
    numbers | select(. > 0 and . == floor and . < 1000000000000)' "$out" 2>/dev/null)" || t=""
  if [[ "$t" =~ ^[1-9][0-9]*$ ]]; then
    FI_AF_CHILD_TOKENS="$t"
    FI_AF_TOKENS=$((FI_AF_TOKENS + t))
  fi
  if (( rc != 0 )) || ! jq -se 'length == 1 and (.[0] |
      .status == "SUCCESS" and (.error == null or .error == ""))' "$out" >/dev/null 2>&1; then
    FI_AF_ENGINE_ERR="agy failed (exit $rc, check sign-in, quota and model)"
  elif (( FI_AF_CHILD_TOKENS == 0 )); then
    FI_AF_ENGINE_ERR="agy returned no valid usage"
  elif ! FI_AF_TEXT="$(jq -er 'if .structured_output != null then .structured_output | objects | tojson
      else .response | strings | select(test("[^[:space:]]")) end' "$out" 2>/dev/null)"; then
    FI_AF_ENGINE_ERR="agy returned no answer"
  fi
  return 0
}
