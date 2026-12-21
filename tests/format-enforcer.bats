#!/usr/bin/env bats
# Tests for hooks/format-enforcer.sh

load 'helpers'

setup() {
  fi_setup_tmp
  fi_init_git
  # github-pr/github-direct require gh — force github-direct via env
  # so the hook hard-blocks (matches its production behavior)
  export FOUND_ISSUES_MODE=github-direct
}

teardown() {
  fi_teardown_tmp
  unset FOUND_ISSUES_MODE
}

HOOK="$(cd "$(dirname "$BATS_TEST_FILENAME")/.." && pwd)/hooks/format-enforcer.sh"

@test "format-enforcer: blocks bare 'PR #N'" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug fixed by PR #5"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"bare 'PR #N'"* ]]
}

@test "format-enforcer: allows canonical (PR: org/repo#N)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug (PR: org/repo#5)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: blocks uppercase status" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [OPEN] 2026-05-08 src/foo.py:42 — bug"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"lowercase"* ]]
}

@test "format-enforcer: blocks [critical] bundled into status" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [critical] 2026-05-08 src/foo.py:42 — bug"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"separate token"* ]]
}

@test "format-enforcer: passes through non-found-issues files" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"src/random.py","content":"PR #5 here"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: silent in local mode (no git)" {
  fi_teardown_tmp
  fi_setup_tmp
  unset FOUND_ISSUES_MODE
  export FOUND_ISSUES_MODE=local
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug PR #5"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: warns (exit 0) in git mode, as PreToolUse additionalContext on stdout for claude" {
  unset FOUND_ISSUES_MODE
  export FOUND_ISSUES_MODE=git FOUND_ISSUES_HARNESS=claude
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug PR #5"}}'
  run bash -c "echo '$input' | '$HOOK' 2>'$TMP/err'"
  [ "$status" -eq 0 ]
  [ ! -s "$TMP/err" ]
  printf '%s' "$output" | jq -e '.hookSpecificOutput.hookEventName == "PreToolUse"' >/dev/null
  printf '%s' "$output" | jq -e '.hookSpecificOutput.additionalContext | contains("found-issues format violations in found-issues.md")' >/dev/null
}

@test "format-enforcer: git mode keeps the advisory on stderr for codex" {
  unset FOUND_ISSUES_MODE
  export FOUND_ISSUES_MODE=git FOUND_ISSUES_HARNESS=codex
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug PR #5"}}'
  run bash -c "echo '$input' | '$HOOK' 2>'$TMP/err'"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  grep -q 'found-issues format violations in found-issues.md' "$TMP/err"
}

@test "format-enforcer: blocks Edit with bad new_string" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{"file_path":"docs/found-issues.md","old_string":"X","new_string":"- [open] 2026-05-08 src/foo.py:42 — bug PR #5"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
}

@test "format-enforcer: respects FOUND_ISSUES_FORMAT_ENFORCER=off" {
  export FOUND_ISSUES_FORMAT_ENFORCER=off
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [OPEN] PR #5 garbage"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
  unset FOUND_ISSUES_FORMAT_ENFORCER
}

@test "format-enforcer: accepts (touched: ...) defer-flow annotation" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [deferred] 2026-05-08 src/foo.py:42 — not now (touched: 2026-05-21, 2026-05-28)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: accepts (touched: ...) with (defer-cycle: N) annotation" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [deferred] 2026-05-08 src/foo.py:42 — not now (touched: 2026-05-21; 2026-05-28) (defer-cycle: 2)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: accepts (reason: ...) defer-flow annotation" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [deferred] 2026-05-08 src/foo.py:42 — not now (reason: tracked in JIRA-1234)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

# === Workflow: [fixed] requires verification token ===
# These guard against the failure mode where an AI manually edits docs/found-issues.md
# to flip [open] → [fixed] without going through /found-issues:sync. The sync flow
# always adds a verification token; a direct edit usually doesn't.

@test "format-enforcer: blocks [fixed] without any verification token" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"verification token"* ]]
}

@test "format-enforcer: blocks Edit transition from open to fixed without verification" {
  # This is the exact incident shape from the 2026-05-21 orchard session.
  old='- [open] 2026-05-08 src/foo.py:42 — bug (suggested: add guard)'
  new='- [fixed] 2026-05-08 src/foo.py:42 — bug (suggested: add guard)'
  input="$(printf '{"hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{"file_path":"docs/found-issues.md","old_string":"%s","new_string":"%s"}}' "$old" "$new")"
  run bash -c "printf '%s' '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"verification token"* ]]
}

@test "format-enforcer: allows [fixed] with (PR: org/repo#N)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (PR: myorg/myrepo#42) (fixed: 2026-05-09)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: allows [fixed] with (commit: <sha>)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (commit: deadbeef) (fixed: 2026-05-09)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: allows [fixed] with (verified: ai)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (verified: ai) (fixed: 2026-05-09)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: allows [fixed] with (verified: review)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (verified: review) (fixed: 2026-05-09)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: allows [fixed] with (closure: tombstone)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (closure: tombstone) (fixed: 2026-05-09)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: blocks [fixed] with only demoted (PR-closed: ...)" {
  # Demoted PR alone is weak evidence per spec — not a verification token.
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (PR-closed: myorg/myrepo#42)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"verification token"* ]]
}

@test "format-enforcer: blocks [fixed] with only demoted (commit-stale: ...)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug (commit-stale: deadbeef)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"verification token"* ]]
}

@test "format-enforcer: [fixed] verification check is silent in local mode" {
  fi_teardown_tmp
  fi_setup_tmp
  unset FOUND_ISSUES_MODE
  export FOUND_ISSUES_MODE=local
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: [fixed] verification check warns (exit 0) in git mode" {
  unset FOUND_ISSUES_MODE
  export FOUND_ISSUES_MODE=git
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-05-08 src/foo.py:42 — bug"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: blocks bare 'PR #N' coexisting with a canonical annotation" {
  # format-spec: a bare ref must be blocked even when the line ALSO carries a
  # canonical (PR: org/repo#N) — the whole-line whitelist let it ride along,
  # invisible to sync and the statusline.
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug, see PR #7 (PR: org/repo#5)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"bare 'PR #N'"* ]]
}

@test "format-enforcer: [fixed] line with bare PR alongside canonical passes (historical exemption)" {
  # [fixed] entries are historical per the spec; rule 1 polices active
  # entries, not history a full-file Write happens to carry.
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [fixed] 2026-03-01 src/old.py:1 — legacy, see PR #100 (PR: org/repo#102) (fixed: 2026-03-02)"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: checks a differently-cased Docs/Found-Issues.md (#164)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"Docs/Found-Issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — bug fixed by PR #5"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"bare 'PR #N'"* ]]
}

@test "format-enforcer: checks a docs/FOUND-ISSUES.md apply_patch hunk (#164)" {
  patch=$'*** Begin Patch\n*** Update File: docs/FOUND-ISSUES.md\n@@\n+- [OPEN] 2026-05-08 src/foo.py:42 — bug\n*** End Patch'
  input="$(jq -nc --arg c "$patch" '{hook_event_name:"PreToolUse",tool_name:"apply_patch",tool_input:{command:$c}}')"
  run bash -c "printf '%s' \"\$1\" | '$HOOK'" _ "$input"
  [ "$status" -eq 2 ]
  [[ "$output" == *"lowercase"* ]]
}

@test "format-enforcer: still ignores an unrelated Docs/ file (#164)" {
  input='{"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":"Docs/notes.md","content":"PR #5 here"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 0 ]
}

@test "format-enforcer: recovery instructions work across harnesses" {
  input='{"tool_name":"Write","tool_input":{"file_path":"docs/found-issues.md","content":"- [open] 2026-05-08 src/foo.py:42 — fixed by PR #5"}}'
  run bash -c "echo '$input' | '$HOOK'"
  [ "$status" -eq 2 ]
  [[ "$output" == *"found-issues log"* ]] || false
  [[ "$output" == *"found-issues annotate-pr"* ]]
}
