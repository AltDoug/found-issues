#!/usr/bin/env bats
# Tests for hooks/post-bash-dispatch.sh — the plugin's single PostToolUse(Bash)
# hook, replacing post-pr-create.sh, post-git-commit.sh, and post-pr-state.sh.
# Routes: gh pr create / git commit (auto-annotate via --hook-auto, surfacing
# only judgment-needed candidates) and gh pr merge|close|reopen (background
# sync, unchanged from the retired post-pr-state.sh).
#
# This file also ports every assertion from the retired
# tests/post-pr-state.bats (prefixed "post-pr-state:" below) so the
# merge/close/reopen route keeps full coverage under the new dispatcher.

load 'helpers'

HOOK="$TEST_REPO_ROOT/hooks/post-bash-dispatch.sh"

setup() {
  fi_setup_tmp
  fi_init_git
  fi_init_github_repo "org/repo"
  fi_use_gh_shim
  export GH_MOCK_REPO_VIEW='{"nameWithOwner":"org/repo"}'
  export FOUND_ISSUES_BIN="$FI_BIN"
  export CLAUDE_CODE_ENTRYPOINT=cli
}

teardown() { fi_teardown_tmp; }

# Build a synthetic PostToolUse(Bash) payload.
#
# NOTE ON A DESIGN-DOC BUG: the design doc sketches this as
# `run bash -c "$(payload ...) | '$HOOK'"`. That does NOT work — jq's
# default output is pretty-printed (multi-line), so once the command
# substitution splices it into the `bash -c "..."` string, bash parses the
# JSON's own tokens (`tool_name:`, `{`, ...) as shell script text instead of
# piping it to the hook as stdin data; the hook then reads empty stdin and
# every test would pass vacuously. Fixed here by calling the builder as a
# real shell function and piping its output directly (`payload | "$HOOK"`),
# with `-c` for compact single-line JSON (irrelevant to the bug but tidier
# to eyeball on failure).
payload() { # $1=command $2=stdout
  jq -nc --arg c "$1" --arg s "$2" \
    '{tool_name:"Bash", tool_input:{command:$c}, tool_response:{stdout:$s, exit_code:"0"}}'
}

run_hook() { # $1=command $2=stdout(optional)
  payload "$1" "${2:-}" | "$HOOK"
}

# For payloads that don't fit the Bash-only shape above (e.g. a non-Bash
# tool_name), pipe raw JSON straight through.
run_hook_raw() { # $1=raw json
  printf '%s' "$1" | "$HOOK"
}

@test "pr create: line-matched entry is SUGGESTED, not annotated" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF='diff --git a/src/foo.py b/src/foo.py\n--- a/src/foo.py\n+++ b/src/foo.py\n@@ -40,6 +40,7 @@\n ctx40\n ctx41\n-old42\n+new42\n+added\n ctx43\n ctx44\n ctx45'
  run run_hook 'gh pr create --fill' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  [[ "$output" == *"SUGGESTIONS"* ]]
  # The confirm command MUST travel with the suggestion — a suggestion with no
  # stated way to confirm it is just an annotation nobody audits. (This replaces
  # the old "one-line report, no --pick" contract, which belonged to the era
  # when the hook wrote the closing form directly.)
  [[ "$output" == *"--pick"* ]]
}

@test "pr create: unmatched-line candidates surface with pick instruction" {
  fi_run log "src/foo.py:99 — wrong cast"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF='diff --git a/src/foo.py b/src/foo.py\n--- a/src/foo.py\n+++ b/src/foo.py\n@@ -40,6 +40,7 @@\n ctx40\n ctx41\n-old42\n+new42\n+added\n ctx43\n ctx44\n ctx45'
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [[ "$output" == *"found-issues annotate-pr 7 --pick"* ]]
  run grep -q '(PR:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "pr create: FOUND_ISSUES_AUTO_ANNOTATE=off falls back to legacy prompt" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [[ "$output" == *"found-issues annotate-pr 7 --pick <path:line>[,...]"* ]]
  run grep -q '(PR:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "pr create: legacy prompt sees a touched file past the first 100 of a large PR" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  fi_run log "src/target.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\t'"$(fi_pr_file_list 100 0)"
  export GH_MOCK_PR_FILES=$'7\t'"$(fi_pr_file_list 150 130)"
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [[ "$output" == *"src/target.py:42"* ]]
  [[ "$output" == *"found-issues annotate-pr 7 --pick <path:line>[,...]"* ]]
}

@test "pr create: an incomplete PR file list is surfaced to the agent" {
  fi_run log "src/target.py:42 — null check"
  # No GH_MOCK_PR_FILES row: the paginated call fails and gh pr view's list is full.
  export GH_MOCK_PR_VIEW=$'7\t'"$(fi_pr_file_list 100 0)"
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [[ "$output" == *"not checked"* ]]
  [[ "$output" == *"--pick"* ]]
}

@test "pr create: legacy prompt surfaces an incomplete PR file list" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  fi_run log "src/target.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\t'"$(fi_pr_file_list 100 50)"
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [[ "$output" == *"found-issues annotate-pr 7 --pick <path:line>[,...]"* ]]
  [[ "$output" == *"not checked"* ]]
}

# ---- a pull request opened with T3 Code's own tool (no Bash call at all) ----
#
# The result shape below is the one T3 Code returned on 2026-11-26
# (agent-config #861): host, repository, number, url, created. How the harness
# hands it to a hook is not fixed (the JSON text, a list of content blocks, or
# the object itself), so each shape has a test.
T3_OK='{"host":"github.com","repository":"org/repo","number":7,"url":"https://github.com/org/repo/pull/7","created":true}'
T3_DIFF='diff --git a/src/foo.py b/src/foo.py\n--- a/src/foo.py\n+++ b/src/foo.py\n@@ -40,6 +40,7 @@\n ctx40\n ctx41\n-old42\n+new42\n+added\n ctx43\n ctx44\n ctx45'

@test "codex Bash pr create: plain string output yields an annotation suggestion" {
  export FOUND_ISSUES_HARNESS=codex
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_hook_raw "$(jq -nc --arg s 'https://github.com/org/repo/pull/7' \
    '{hook_event_name:"PostToolUse", tool_name:"Bash", tool_input:{command:"gh pr create"}, tool_response:$s}')"
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  printf '%s' "$output" | jq -e '.hookSpecificOutput.additionalContext | contains("SUGGESTIONS")'
}

t3_payload() { # $1=tool_response as raw JSON, $2=tool name (optional)
  jq -nc --argjson r "$1" --arg n "${2:-mcp__t3-code__pull_request_create}" \
    '{hook_event_name:"PostToolUse", tool_name:$n, tool_input:{title:"t", body:"b"}, tool_response:$r}'
}

run_t3_hook() { # $1=tool_response as raw JSON, $2=tool name (optional)
  t3_payload "$1" "${2:-}" | "$HOOK"
}

@test "t3 pr create: a result handed over as JSON text is SUGGESTED, not annotated" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$(jq -nc --arg s "$T3_OK" '$s')"
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  [[ "$output" == *"SUGGESTIONS"* ]]
  [[ "$output" == *"--pick"* ]]
  run grep -q '(PR:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: a result handed over as content blocks is SUGGESTED" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$(jq -nc --arg s "$T3_OK" '[{type:"text", text:$s}]')"
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  [[ "$output" == *"SUGGESTIONS"* ]]
}

@test "t3 pr create: content blocks whose text writes slashes as backslash-slash are still read" {
  # JSON may escape "/" as "\/". Wrapped in a content block and flattened with
  # tojson, each of those backslashes is doubled, and the URL only matches
  # because the hook drops backslashes first.
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  esc='{"host":"github.com","repository":"org\/repo","number":7,"url":"https:\/\/github.com\/org\/repo\/pull\/7","created":true}'
  run run_t3_hook "$(jq -nc --arg s "$esc" '[{type:"text", text:$s}]')"
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  [[ "$output" == *"SUGGESTIONS"* ]]
}

@test "t3 pr create: a pull request opened on another machine (environmentId) is not annotated here" {
  # With environmentId the tool acts in a thread on another machine: the pull
  # request comes from that machine's checkout, not from the one holding this
  # ledger, even when both are clones of the same repository.
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_hook_raw "$(jq -nc --argjson r "$T3_OK" \
    '{hook_event_name:"PostToolUse", tool_name:"mcp__t3-code__pull_request_create", tool_input:{title:"t", body:"b", environmentId:"0a9b197b"}, tool_response:$r}')"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: a Bash call that only mentions the tool by name is not a pull request" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_hook 'rg mcp__t3-code__pull_request_create hooks/' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: a result handed over as an object is SUGGESTED" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$T3_OK"
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  [[ "$output" == *"SUGGESTIONS"* ]]
}

@test "codex T3 pr create: underscore tool name yields an annotation suggestion" {
  export FOUND_ISSUES_HARNESS=codex
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$T3_OK" mcp__t3_code__pull_request_create
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
  printf '%s' "$output" | jq -e '.hookSpecificOutput.additionalContext | contains("SUGGESTIONS")'
}

@test "t3 pr create: unmatched-line candidates surface with the pick instruction" {
  fi_run log "src/foo.py:99 — wrong cast"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$T3_OK"
  [ "$status" -eq 0 ]
  [[ "$output" == *"found-issues annotate-pr 7 --pick"* ]]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: FOUND_ISSUES_AUTO_ANNOTATE=off falls back to the legacy prompt" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  run run_t3_hook "$T3_OK"
  [ "$status" -eq 0 ]
  [[ "$output" == *"found-issues annotate-pr 7 --pick <path:line>[,...]"* ]]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: a pull request opened in another repository is not annotated here" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook '{"host":"github.com","repository":"other/thing","number":7,"url":"https://github.com/other/thing/pull/7","created":true}'
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: a failed create (no pull request URL in the result) is silent" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  run run_t3_hook '"Source control provider github failed in createChangeRequest: GitHub returned an error: Validation Failed; No commits between main and main"'
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: the result is read with the relevance gate switched off too" {
  export FOUND_ISSUES_HOOK_GATES=off
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$T3_OK"
  [ "$status" -eq 0 ]
  grep -q '(PR-auto: org/repo#7)' docs/found-issues.md
}

@test "t3 pr create: another T3 tool whose result carries a pull request URL does nothing" {
  fi_run log "src/foo.py:42 — null check"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF="$T3_DIFF"
  run run_t3_hook "$T3_OK" mcp__t3-code__pull_request_read
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run grep -q '(PR' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "t3 pr create: hooks.json sends the tool to this hook" {
  run jq -r '.hooks.PostToolUse[] | select(.matcher == "mcp__t3-code__pull_request_create") | .hooks[].command' \
    "$TEST_REPO_ROOT/hooks/hooks.json"
  [ "$status" -eq 0 ]
  [[ "$output" == *"/hooks/post-bash-dispatch.sh"* ]]
}

@test "git commit: line-matched entry is SUGGESTED, not annotated" {
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  run run_hook 'git commit -m fix' ''
  [ "$status" -eq 0 ]
  grep -q '(commit-auto:' docs/found-issues.md
}

@test "git commit: a second hook run on an unmoved HEAD (failed or no-op commit) does not re-annotate" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  run run_hook 'git commit -m fix' ''
  [ "$status" -eq 0 ]
  [[ "$output" == *"touches files referenced"* ]]
  # HEAD has not moved: the next commit attempt failed or changed nothing.
  run run_hook 'git commit -m fix' ''
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "git commit: message mentioning gh pr create still triggers commit route" {
  # Regression test for the route-shadow finding: the pr-create route used
  # to match ANY command containing the substring "gh pr create" (even one
  # sitting inside a git commit message) and exit early, so the commit
  # route below it never ran. The routes are now evaluated independently.
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m "add gh pr create hook"
  run run_hook 'git commit -m "add gh pr create hook"' ''
  [ "$status" -eq 0 ]
  grep -q '(commit-auto:' docs/found-issues.md
}

@test "chained git commit and gh pr create: both routes suggest independently" {
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  fi_run log "src/bar.py:42 — wrong cast"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  export GH_MOCK_PR_VIEW=$'7\tsrc/bar.py'
  export GH_MOCK_PR_DIFF='diff --git a/src/bar.py b/src/bar.py\n--- a/src/bar.py\n+++ b/src/bar.py\n@@ -40,6 +40,7 @@\n ctx40\n ctx41\n-old42\n+new42\n+added\n ctx43\n ctx44\n ctx45'
  run run_hook 'git commit -m fix && gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  grep -q 'src/foo.py:2 .*(commit-auto:' docs/found-issues.md
  grep -q 'src/bar.py:42 .*(PR-auto: org/repo#7)' docs/found-issues.md
}

@test "merge route non-exclusive: chained git commit and gh pr merge both fire" {
  # Regression test for the second route-shadow finding: the merge/close/
  # reopen route used to exit early (its own `exit 0`) BEFORE the pr-create
  # and git-commit routes, so a chained `git commit -m fix && gh pr merge 7`
  # never reached the commit-annotation route below it. The merge route is
  # now evaluated LAST and no longer exits early, so both the commit
  # annotation and the background sync fire from one combined command.
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  marker="$TMP/sync-ran"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'git commit -m fix && gh pr merge 7 --squash' ''
  [ "$status" -eq 0 ]
  grep -q 'src/foo.py:2 .*(commit-auto:' docs/found-issues.md
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "merge route ordering: autosync snapshot already contains the commit annotation" {
  # Proves the merge route's background sync is spawned AFTER the
  # synchronous commit-annotation route has already written to the ledger,
  # rather than racing it: FOUND_ISSUES_AUTOSYNC_CMD snapshots
  # docs/found-issues.md into a separate file the moment it runs, and that
  # snapshot already shows the (commit:) annotation.
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  snap="$TMP/snap.md"
  export FOUND_ISSUES_AUTOSYNC_CMD="cp '$TMP/docs/found-issues.md' '$snap'"
  run run_hook 'git commit -m fix && gh pr merge 7 --squash' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$snap" ] && break; sleep 1; done
  [ -f "$snap" ]
  grep -q 'src/foo.py:2 .*(commit-auto:' "$snap"
}

@test "missing harness lib: hook exits 0 and still emits plain text" {
  # Fail-open regression test: harness.sh (and thus fi_emit_post_context)
  # is missing from the resolved lib dir, but the default auto-annotate
  # path still needs every lib file bin/found-issues sources for itself —
  # so this copies the real lib dir minus harness.sh, rather than pointing
  # at a truly empty directory, which would also break the found-issues
  # binary the hook shells out to.
  #
  # Copy-all-then-remove rather than naming the survivors: the CLI's source
  # list grows as the tracked cmd_* extraction moves groups into lib/, and a
  # hand-maintained list turns each of those moves into an unrelated failure
  # here (v2.2.5 statusline extraction was the first).
  fi_run log "src/foo.py:99 — wrong cast"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF='diff --git a/src/foo.py b/src/foo.py\n--- a/src/foo.py\n+++ b/src/foo.py\n@@ -40,6 +40,7 @@\n ctx40\n ctx41\n-old42\n+new42\n+added\n ctx43\n ctx44\n ctx45'
  local libcopy="$TMP/lib-no-harness"
  mkdir -p "$libcopy"
  cp "$FI_LIB_DIR"/*.sh "$libcopy"/
  rm -f "$libcopy/harness.sh"
  export FOUND_ISSUES_LIB_DIR="$libcopy"
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  [[ "$output" == *"found-issues annotate-pr 7 --pick"* ]]
}

@test "unrelated bash command: silent exit 0" {
  run run_hook 'ls -la' ''
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "pr merge: dispatches background sync via FOUND_ISSUES_AUTOSYNC_CMD" {
  marker="$TMP/sync-ran"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'gh pr merge 7 --squash' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "pr merge: a quoted mention of gh pr merge does not dispatch a sync" {
  marker="$TMP/sync-ran"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'echo "next: gh pr merge 7 --squash"' ''
  [ "$status" -eq 0 ]
  sleep 2
  [ ! -f "$marker" ]
}

@test "git commit: a quoted mention of git commit does not run the commit route" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  run run_hook "echo 'remember to git commit -m fix'" ''
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "git commit: a commit after cd into another directory is not annotated against this repo" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  run run_hook 'cd /elsewhere && git commit -m fix' ''
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "git commit: a commit after cd into a different real repo is not annotated against this repo" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  other="$(mktemp -d "$TMP/other.XXXXXX")"
  git -C "$other" init -q
  run run_hook "cd $other && git commit -m fix" ''
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "git commit: cd into this same repo (absolute path or subdir) still runs the commit route" {
  export FOUND_ISSUES_AUTO_ANNOTATE=off
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
  run run_hook "cd $PWD && git commit -m fix" ''
  [ "$status" -eq 0 ]
  [[ "$output" == *"touches files referenced"* ]]
  # Fresh HEAD marker so the second case is not suppressed by the first.
  rm -f "$(git rev-parse --git-dir)/found-issues-last-head"
  run run_hook "cd src && git commit -m fix" ''
  [ "$status" -eq 0 ]
  [[ "$output" == *"touches files referenced"* ]]
}

# === commit lands in another repository (#166, 3.10.0) ===
# The commit route used to decide only from a leading cd/pushd in the command
# text. It now decides by the commit itself: the sha git prints ("[branch sha]")
# must exist in the ledger repo; with no sha in the output the directory the
# command ran in (payload .cwd, cd/pushd, git -C) must be inside the ledger repo.

# payload with a printed stdout and an optional payload cwd.
payload_ctx() { # $1=command $2=stdout $3=cwd(optional)
  jq -nc --arg c "$1" --arg s "$2" --arg d "${3:-}" \
    '{tool_name:"Bash", tool_input:{command:$c}, tool_response:{stdout:$s, exit_code:"0"}}
     + (if $d == "" then {} else {cwd:$d} end)'
}

run_hook_ctx() { payload_ctx "$@" | "$HOOK"; }

# Seed this repo with a fixing commit for src/foo.py:2 (entry logged between).
_seed_fix_commit() {
  mkdir -p src
  printf 'l1\nl2\nl3\n' > src/foo.py
  git add -A && git commit -q -m seed
  fi_run log "src/foo.py:2 — bug"
  printf 'l1\nFIX\nl3\n' > src/foo.py
  git add -A && git commit -q -m fix
}

# A second, unrelated repo holding its own commit; sets OTHER and OTHER_SHA.
_make_other_repo() {
  OTHER="$(mktemp -d "$TMP/other.XXXXXX")"
  git -C "$OTHER" init -q -b main
  git -C "$OTHER" config user.email other@example.com
  git -C "$OTHER" config user.name Other
  git -C "$OTHER" commit -q --allow-empty -m "other work"
  OTHER_SHA="$(git -C "$OTHER" rev-parse --short=7 HEAD)"
}

@test "git commit: payload cwd in another repo is not annotated against this repo" {
  _seed_fix_commit
  _make_other_repo
  run run_hook_ctx 'git commit -m fix' '' "$OTHER"
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "git commit: a sha printed by git that is not in this repo is not annotated" {
  _seed_fix_commit
  _make_other_repo
  run run_hook_ctx 'git commit -m fix' "[main $OTHER_SHA] other work" ""
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "git commit: bash -c with a quoted cd into another repo is not annotated" {
  _seed_fix_commit
  _make_other_repo
  run run_hook_ctx "bash -c 'cd $OTHER && git commit -m fix'" "[main $OTHER_SHA] other work" ""
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "git commit: git -C into another repo is not annotated" {
  _seed_fix_commit
  _make_other_repo
  run run_hook_ctx "git -C $OTHER commit -m fix" "[main $OTHER_SHA] other work" ""
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "git commit: git -C into another repo with no sha in the output is not annotated" {
  _seed_fix_commit
  _make_other_repo
  run run_hook_ctx "git -C $OTHER commit -m fix" "" ""
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "git commit: git -C this repo is still annotated" {
  _seed_fix_commit
  sha="$(git rev-parse --short=7 HEAD)"
  run run_hook_ctx "git -C $PWD commit -m fix" "[main $sha] fix" ""
  [ "$status" -eq 0 ]
  grep -q "src/foo.py:2 .*(commit-auto: $sha)" docs/found-issues.md
}

@test "git commit: a same-repo commit with its sha printed and a payload cwd in a subdir is annotated" {
  _seed_fix_commit
  sha="$(git rev-parse --short=7 HEAD)"
  run run_hook_ctx 'git commit -m fix' "[main $sha] fix" "$PWD/src"
  [ "$status" -eq 0 ]
  grep -q "src/foo.py:2 .*(commit-auto: $sha)" docs/found-issues.md
}

# A linked worktree shares the object store, so the sha exists here too; the
# commit still belongs to the worktree's own checkout and ledger.
@test "git commit: a commit made in a linked worktree is not annotated into this ledger" {
  _seed_fix_commit
  WT="$(cd "$(mktemp -d "$TMP/wt.XXXXXX")" && pwd -P)/linked"
  git worktree add -q -b wt-branch "$WT"
  printf 'l1\nFIX2\nl3\n' > "$WT/src/foo.py"
  git -C "$WT" -c user.email=t@e.com -c user.name=T commit -q -am "wt fix"
  sha="$(git -C "$WT" rev-parse --short=7 HEAD)"
  run run_hook_ctx "cd $WT && git commit -m fix" "[wt-branch $sha] wt fix" ""
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
  run run_hook_ctx "git -C $WT commit -m fix" "[wt-branch $sha] wt fix" ""
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
  run run_hook_ctx "git commit -m fix" "[wt-branch $sha] wt fix" "$WT"
  [ "$status" -eq 0 ]
  run grep -q '(commit-auto:' docs/found-issues.md
  [ "$status" -ne 0 ]
}

@test "codex harness: candidate surface is additionalContext JSON" {
  unset CLAUDE_CODE_ENTRYPOINT 2>/dev/null || true
  export PLUGIN_DATA="$TMP/plugdata"
  fi_run log "src/foo.py:99 — wrong cast"
  export GH_MOCK_PR_VIEW=$'7\tsrc/foo.py'
  export GH_MOCK_PR_DIFF='diff --git a/src/foo.py b/src/foo.py\n--- a/src/foo.py\n+++ b/src/foo.py\n@@ -40,6 +40,7 @@\n ctx40\n ctx41\n-old42\n+new42\n+added\n ctx43\n ctx44\n ctx45'
  run run_hook 'gh pr create' 'https://github.com/org/repo/pull/7'
  [ "$status" -eq 0 ]
  # Verified against Codex 0.144.5's PostToolUse hook-output schema (Task 11):
  # additionalContext nests under hookSpecificOutput with hookEventName.
  printf '%s' "$output" | jq -e '.hookSpecificOutput.additionalContext' >/dev/null
  [ "$(printf '%s' "$output" | jq -r '.hookSpecificOutput.hookEventName')" = "PostToolUse" ]
}

# --- ported from the retired tests/post-pr-state.bats ---

run_t3_merge() {
  run_hook_raw "$(jq -nc --argjson response "$1" --arg env "${2:-}" \
    --arg name "${3:-mcp__t3-code__pull_request_merge}" \
    '{hook_event_name:"PostToolUse", tool_name:$name,
      tool_input:{number:7, auto:true, environmentId:$env}, tool_response:$response}')"
}

@test "codex T3 pr merge: underscore tool name starts sync for a confirmed merge" {
  export FOUND_ISSUES_HARNESS=codex
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  merge='{"host":"github.com","repository":"org/repo","number":7,"state":"merged"}'
  run run_t3_merge "$merge" "" mcp__t3_code__pull_request_merge
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "t3 pr merge: a confirmed local merge starts background sync" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  merge='{"host":"github.com","repository":"org/repo","number":7,"state":"merged"}'
  for shape in "$merge" "$(jq -nc --argjson m "$merge" '{structuredContent:$m}')" \
    "$(jq -nc --arg m "$merge" '[{type:"text",text:$m}]')" "$(jq -nc --arg m "$merge" '$m')"; do
    run run_t3_merge "$shape"
    [ "$status" -eq 0 ]
    [ -z "$output" ]
    for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
    [ -f "$marker" ]
    rm "$marker"
  done
}

@test "t3 pr merge: pending, unread, failed, or unrelated events do not sync" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  merge='{"host":"github.com","repository":"org/repo","number":7,"state":"merged"}'
  for shape in "${merge/merged/open}" "${merge/merged/closed}" \
    "${merge/\"merged\"/null}" "${merge/org\/repo/other\/repo}" \
    "${merge/github.com/git.example}" \
    "$(jq -nc --argjson m "$merge" '{isError:true, structuredContent:$m}')"; do
    run run_t3_merge "$shape"
    [ "$status" -eq 0 ]
    [ -z "$output" ]
  done
  run run_t3_merge "$merge" remote-machine
  [ "$status" -eq 0 ]
  FOUND_ISSUES_POST_PR_STATE=off run run_t3_merge "$merge"
  [ "$status" -eq 0 ]
  sleep 1
  [ ! -e "$marker" ]
}

@test "t3 pr merge: Claude PostToolUse registers the dispatcher" {
  jq -e '.hooks.PostToolUse[] | select(.matcher == "mcp__t3-code__pull_request_merge")
    | .hooks[].command | contains("post-bash-dispatch.sh")' "$TEST_REPO_ROOT/hooks/hooks.json"
}

@test "post-pr-state: fires sync on 'gh pr merge'" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'gh pr merge 42 --squash' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "post-pr-state: fires sync on 'gh pr close'" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'gh pr close 7' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "post-pr-state: fires sync on 'gh pr reopen'" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'gh pr reopen 7' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "post-pr-state: fires sync when 'gh pr merge' appears after '&&'" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'git push && gh pr merge --auto' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "post-pr-state: does NOT fire on 'gh pr create'" {
  # gh pr create is the annotate route's territory; the merge/close/reopen
  # route should ignore it so we don't double-spawn sync.
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'gh pr create --title foo' ''
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
}

@test "post-pr-state: does NOT fire on unrelated Bash" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'ls -la' ''
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
}

@test "post-pr-state: does NOT fire on 'git push'" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook 'git push origin main' ''
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
}

@test "post-pr-state: substring match avoids false positives ('mergeable' in another arg)" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook "echo 'mergeable status'" ''
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
}

@test "post-pr-state: respects FOUND_ISSUES_POST_PR_STATE=off" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  export FOUND_ISSUES_POST_PR_STATE=off
  run run_hook 'gh pr merge 42' ''
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
}

@test "post-pr-state: ignores non-Bash tool events" {
  marker="$TMP/sync-marker"
  export FOUND_ISSUES_AUTOSYNC_CMD="touch '$marker'"
  run run_hook_raw '{"hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{"file_path":"foo"}}'
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
}

@test "post-pr-state: default dispatch survives a CLI path containing a space" {
  marker="$TMP/sync-marker"
  mkdir -p "$TMP/spaced dir"
  cat > "$TMP/spaced dir/fi-mock" <<MOCK
#!/usr/bin/env bash
[[ "\$1" == "sync" ]] && touch "$marker"
MOCK
  chmod +x "$TMP/spaced dir/fi-mock"
  export FOUND_ISSUES_BIN="$TMP/spaced dir/fi-mock"
  run run_hook 'gh pr merge 12 --squash' ''
  [ "$status" -eq 0 ]
  for i in 1 2 3 4 5; do [ -f "$marker" ] && break; sleep 1; done
  [ -f "$marker" ]
}

@test "pr merge: background sync closes entries but never auto-archives" {
  # `gh pr merge` from an agent is not a request to archive; the background
  # sync it triggers must not rewrite the tracked archive (v2.9.1).
  unset FOUND_ISSUES_AUTOSYNC_CMD
  fi_seed_archive_bait
  run run_hook 'gh pr merge 7 --squash' ''
  [ "$status" -eq 0 ]
  fi_wait_for_bait_tombstone
  sleep 1
  fi_assert_synced_not_archived
}
