#!/usr/bin/env bash
# post-bash-dispatch.sh — the plugin's single PostToolUse(Bash) hook. It also
# receives T3 Code's pull-request create and merge tools. They take the PR
# suggestion and background sync routes respectively.
#
# Routes on the executed command:
#   gh pr create            → record line-matched entries as SUGGESTIONS
#                             ((PR-auto: ...), never closing — see fi_auto_form
#                             in lib/annotate.sh); surface candidates needing
#                             model judgment
#   git commit               → same, against HEAD (--hook-auto)
#   gh pr merge|close|reopen → background `found-issues sync` (statusline
#                             freshness; moved verbatim from post-pr-state.sh)
#
# All three routes are non-exclusive and evaluated independently — a single
# Bash call can legitimately satisfy more than one (e.g. `git commit -m x &&
# gh pr create`, or `gh pr create ... && gh pr merge N --auto`), so the
# pr-create and git-commit routes append their context text to an
# accumulator instead of emitting immediately, and the merge/close/reopen
# route no longer exits early either. The routes are evaluated in this
# fixed order: pr-create, then git-commit, then merge/close/reopen LAST.
# The merge route spawns a detached background `found-issues sync`;
# running it after the two synchronous annotation routes means sync sees
# the annotations they just wrote instead of racing them — both sides do
# an atomic tmp-file-then-mv rewrite of the same ledger file, so a
# concurrent sync could otherwise read a stale copy or clobber the
# annotation update. The accumulator is emitted via fi_emit_post_context
# exactly ONCE at the end: on Codex the hook's stdout must be a single JSON
# object, so two emissions would be invalid.
#
# Replaces post-pr-create.sh, post-git-commit.sh, post-pr-state.sh (v2.0.0):
# one process + one jq parse per Bash call instead of three.
#
# Exit code: 0 always (additive; never blocks).
# Output: via fi_emit_post_context (hookSpecificOutput JSON on both harnesses).
# Opt-outs: FOUND_ISSUES_AUTO_ANNOTATE=off (prompt-only legacy behavior),
#           FOUND_ISSUES_POST_PR_STATE=off (skip merge-route sync).

set -euo pipefail

IFS= read -r -d '' input || true

# Zero-fork relevance gate (lib/hook-gate.sh): every route below needs
# "commit", or "gh" plus one of its four verbs, in the command — or an
# AUTOFIX-QUEUED / AUTOFIX-SWEEP-DUE marker anywhere in the payload (it lives in tool_response,
# not the command; a plain substring test, zero forks). Anything else exits
# here, before any jq/$(...). A missing lib or an untrustworthy gate falls
# through to the full path.
__fi_hook_dir="${BASH_SOURCE[0]%/*}"
[[ "$__fi_hook_dir" == "${BASH_SOURCE[0]}" ]] && __fi_hook_dir=.
# shellcheck source=../lib/hook-gate.sh
if [[ -f "$__fi_hook_dir/../lib/hook-gate.sh" ]] \
    && source "$__fi_hook_dir/../lib/hook-gate.sh" && fi_gate_text "$input"; then
  fi_gate_has commit \
    || { fi_gate_has gh && fi_gate_has create merge close reopen; } \
    || [[ "$input" == *AUTOFIX-QUEUED* || "$input" == *AUTOFIX-SWEEP-DUE* ]] \
    || [[ "$input" == *mcp__t3[-_]code__pull_request_create* || "$input" == *mcp__t3[-_]code__pull_request_merge* ]] \
    || exit 0
fi

command -v jq >/dev/null 2>&1 || exit 0

get_field() {
  printf '%s' "$input" | jq -r "$1 // empty" 2>/dev/null || true
}

# T3 tools have no Bash command to classify. Claude's namespace uses a
# hyphen, and Codex's uses an underscore.
tool_name="$(get_field '.tool_name')"
t3_pr=0 t3_merge=0
case "$tool_name" in
  Bash) ;;
  mcp__t3[-_]code__pull_request_create) t3_pr=1 ;;
  mcp__t3[-_]code__pull_request_merge) t3_merge=1 ;;
  *) exit 0 ;;
esac
cmd=""
if (( t3_pr || t3_merge )); then
  # With environmentId the tool acts in a thread on ANOTHER machine: that pull
  # request comes from that machine's checkout, not from the one holding this
  # ledger, even when both are clones of one repository.
  [[ -n "$(get_field '.tool_input.environmentId')" ]] && exit 0
else
  cmd="$(get_field '.tool_input.command')"
  [[ -z "$cmd" ]] && exit 0
fi
# The commit and merge routes match against the command with quoted spans
# removed, so a command that merely MENTIONS `git commit` / `gh pr merge`
# inside a string (echo, grep, a commit message) does not trigger them.
cmd_unquoted="$(printf '%s' "$cmd" | sed -E -e 's/"[^"]*"//g' -e "s/'[^']*'//g")"

# --- shared resolution (same chain as the retired hooks) ---
__fi_hook_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd)"
FI_BIN="${FOUND_ISSUES_BIN:-found-issues}"
if ! command -v "$FI_BIN" >/dev/null 2>&1; then
  if [[ -n "${CLAUDE_PLUGIN_ROOT:-}" && -x "$CLAUDE_PLUGIN_ROOT/bin/found-issues" ]]; then
    FI_BIN="$CLAUDE_PLUGIN_ROOT/bin/found-issues"
  elif [[ -x "$__fi_hook_dir/../bin/found-issues" ]]; then
    FI_BIN="$__fi_hook_dir/../bin/found-issues"
  else
    exit 0
  fi
fi
lib_dir="${FOUND_ISSUES_LIB_DIR:-$__fi_hook_dir/../lib}"
[[ -f "$lib_dir/harness.sh" ]] && source "$lib_dir/harness.sh"

# Fail-open: harness.sh may be missing (broken install, stripped plugin dir).
# The routes below call fi_emit_post_context unconditionally, so without this
# fallback a missing harness.sh would exit 127 with stderr noise — violating
# this hook's own "Exit code: 0 always" contract. Plain-text output matches
# legacy (pre-harness) Claude-only behavior.
if ! declare -F fi_emit_post_context >/dev/null 2>&1; then
  fi_emit_post_context() { printf '%s\n' "${1:-}"; }
fi

# ============ legacy fallback prompts (FOUND_ISSUES_AUTO_ANNOTATE=off) =====
# Adapted from the retired post-pr-create.sh / post-git-commit.sh
# matching-scan + prompt bodies. The variable plumbing changed
# (pr_num arrives as $1 / commit defaults to HEAD, since the shared block
# above already resolved FI_BIN/lib_dir and the caller already extracted
# pr_num). Guard clauses `return` (not `exit`) and the prompt body is
# printed on stdout rather than emitted directly: callers capture it via
# command substitution and append it to the shared accumulator, which goes
# through fi_emit_post_context (Codex-safe JSON) exactly once at the very
# end of the script. Bash requires function definitions before use, so
# these sit above the routing blocks that call them.

legacy_pr_prompt() {
  local pr_num="$1"

  if [[ -f "$lib_dir/parse-entries.sh" ]]; then
    # shellcheck source=../lib/parse-entries.sh
    source "$lib_dir/parse-entries.sh"
  else
    return 0
  fi

  local issues_file
  issues_file="$(fi_find_issues_file 2>/dev/null || true)"
  [[ -z "$issues_file" || ! -f "$issues_file" ]] && return 0

  if ! command -v gh >/dev/null 2>&1 || ! gh auth status >/dev/null 2>&1; then
    return 0
  fi

  [[ -f "$lib_dir/annotate.sh" ]] || return 0
  # shellcheck source=../lib/annotate.sh
  source "$lib_dir/annotate.sh"
  local touched_files note_f pr_note=""
  note_f="$(mktemp "${TMPDIR:-/tmp}/fi-pr-note.XXXXXX" 2>/dev/null)" || note_f=/dev/null
  touched_files="$(fi_pr_touched_files "$pr_num" 2>"$note_f")"
  pr_note="$(grep -F 'were not checked' "$note_f" 2>/dev/null || true)"
  [[ "$note_f" != /dev/null ]] && rm -f "$note_f"
  [[ -z "$touched_files" ]] && return 0

  local repo_id
  repo_id="$(gh repo view --json nameWithOwner --jq '.nameWithOwner' 2>/dev/null || true)"
  local already_annotated_pattern="\\(PR: $repo_id#$pr_num\\)"

  local matching="" entry e_path tf
  while IFS= read -r entry; do
    [[ -z "$entry" ]] && continue
    if [[ "$entry" =~ $already_annotated_pattern ]]; then
      continue
    fi

    fi_parse_entry_vars "$entry" || continue
    e_path="$FE_path"
    [[ -z "$e_path" ]] && continue

    while IFS= read -r tf; do
      [[ -z "$tf" ]] && continue
      if [[ "$tf" == "$e_path" || "$tf" == */"$e_path" || "$e_path" == */"$tf" ]]; then
        matching+="$entry"$'\n'
        break
      fi
    done <<< "$touched_files"
  done < <(fi_entries "$issues_file" open 2>/dev/null)

  if [[ -z "$matching" && -z "$pr_note" ]]; then
    return 0
  fi
  [[ -z "$matching" ]] && matching="(none in the files checked)"$'\n'
  [[ -n "$pr_note" ]] && matching+="$pr_note"$'\n'

  printf '%s' "## found-issues — PR #$pr_num touches files referenced by [open] entries

$matching
If your PR addresses any of these, confirm those entries with:
  found-issues annotate-pr $pr_num --pick <path:line>[,...]
The format-enforcer hook will block bare \`PR #$pr_num\` references — only
the canonical \`(PR: $repo_id#$pr_num)\` annotation is accepted."
}

legacy_commit_prompt() {
  if [[ -f "$lib_dir/parse-entries.sh" ]]; then
    # shellcheck source=../lib/parse-entries.sh
    source "$lib_dir/parse-entries.sh"
  else
    return 0
  fi

  if ! git rev-parse --git-dir >/dev/null 2>&1; then
    return 0
  fi

  local issues_file
  issues_file="$(fi_find_issues_file 2>/dev/null || true)"
  [[ -z "$issues_file" || ! -f "$issues_file" ]] && return 0

  local short_sha
  short_sha="$(git rev-parse --short=7 HEAD 2>/dev/null || true)"
  [[ -z "$short_sha" ]] && return 0

  local touched_files
  touched_files="$(git show --name-only --format= HEAD 2>/dev/null | grep -v '^$' || true)"
  [[ -z "$touched_files" ]] && return 0

  local already_annotated_pattern="\\(commit: $short_sha\\)"

  local matching="" entry e_path tf
  while IFS= read -r entry; do
    [[ -z "$entry" ]] && continue
    if [[ "$entry" =~ $already_annotated_pattern ]]; then
      continue
    fi

    fi_parse_entry_vars "$entry" || continue
    e_path="$FE_path"
    [[ -z "$e_path" ]] && continue

    while IFS= read -r tf; do
      [[ -z "$tf" ]] && continue
      if [[ "$tf" == "$e_path" || "$tf" == */"$e_path" || "$e_path" == */"$tf" ]]; then
        matching+="$entry"$'\n'
        break
      fi
    done <<< "$touched_files"
  done < <(fi_entries "$issues_file" open 2>/dev/null)

  if [[ -z "$matching" ]]; then
    return 0
  fi

  printf '%s' "## found-issues — commit $short_sha touches files referenced by [open] entries

$matching
If your commit fixes any of these, run
\`found-issues annotate-commit $short_sha --pick <path:line>\` now for exactly
those entries (without --pick it only writes a non-closing suggestion).

When the commit lands on the default branch (or already has, for direct
pushes), \`found-issues sync\` will auto-flip these to [fixed]."
}

# The routes below call the CLI with --hook-auto. rc 2 is a usage error, and
# that call has none on a current CLI, so the CLI is older than this hook (an
# older found-issues earlier on PATH; ledger hooks/post-bash-dispatch.sh:232).
# hook_auto_run then retries with the plugin's own CLI; when that is missing
# or fails the same way, the route falls back to the manual prompt instead of
# dropping silently. Sets HA_OUT, HA_RC, HA_SKEW (the CLI that rejected the
# flag) and HA_ALT (the CLI that answered instead).
hook_auto_run() { # $1=stderr file, rest = CLI arguments
  local errf="$1" alt self
  shift
  HA_SKEW="" HA_ALT=""
  HA_OUT="$("$FI_BIN" "$@" 2>"$errf")" && HA_RC=0 || HA_RC=$?
  [[ "$HA_RC" -eq 2 ]] || return 0
  self="$(command -v "$FI_BIN" 2>/dev/null || printf '%s' "$FI_BIN")"
  HA_SKEW="$self"
  for alt in "${CLAUDE_PLUGIN_ROOT:+$CLAUDE_PLUGIN_ROOT/bin/found-issues}" "$__fi_hook_dir/../bin/found-issues"; do
    [[ -n "$alt" && -x "$alt" && ! "$alt" -ef "$self" ]] || continue
    HA_OUT="$("$alt" "$@" 2>"$errf")" && HA_RC=0 || HA_RC=$?
    if [[ "$HA_RC" -ne 2 ]]; then HA_ALT="$alt"; return 0; fi
  done
}

skew_note() {
  if [[ -n "$HA_ALT" ]]; then
    printf '%s' "## found-issues — the CLI at $HA_SKEW rejected --hook-auto (rc 2)

It is older than this hook, so the plugin's own CLI ($HA_ALT) annotated
instead. Update the older copy or remove it from PATH."
  else
    printf '%s' "## found-issues — the CLI at $HA_SKEW rejected --hook-auto (rc 2)

It looks older than this hook, so nothing was annotated automatically. Update
it or remove the stale copy from PATH; the manual prompt follows."
  fi
}

# Accumulator for pr-create / git-commit route output. Both routes below
# are evaluated independently (non-exclusive) and append here instead of
# emitting immediately; a single fi_emit_post_context call at the bottom of
# the script flushes it exactly once. See header comment for why. (The
# merge/close/reopen route, last below, never appends to this — it produces
# no ctx text of its own.)
ctx=""

# ============ route: gh pr create → annotate ============
# Anchored the same way as the merge/close/reopen matcher below (rather than
# a bare substring match) so a commit message that merely mentions the words
# "gh pr create" doesn't behave differently here than it does anywhere else
# — the /pull/N stdout guard below is still the main false-positive gate.
if (( t3_pr )) || [[ "$cmd" =~ (^|[[:space:];|&])gh[[:space:]]+pr[[:space:]]+create([[:space:]]|$) ]]; then
  if (( t3_pr )); then
    # The tool's result ({host, repository, number, url, created}) reaches a
    # hook as the object, as its JSON text, or wrapped in content blocks,
    # depending on the harness. Flatten whichever it is to one text and drop
    # the backslashes nesting adds: the URL guard below needs nothing else.
    stdout="$(printf '%s' "$input" \
      | jq -r '.tool_response | if type == "string" then . else tojson end' 2>/dev/null || true)"
    stdout="${stdout//\\/}"
  else
    # Codex Bash sends command output as plain text. Claude sends stdout
    # in an object.
    stdout="$(get_field '.tool_response | if type == "string" then . else .stdout end')"
  fi
  pr_num=""
  re_pr_url='github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)/pull/([0-9]+)'
  if [[ "$stdout" =~ $re_pr_url ]]; then
    pr_num="${BASH_REMATCH[2]}"
    pr_slug="${BASH_REMATCH[1]}"
    # `cd elsewhere && gh pr create` opens a PR in ANOTHER repo; its number
    # would be matched against this repo's unrelated entries. Skip when the
    # URL's owner/repo differs from this repo's origin (case-insensitive).
    # An origin that is not a GitHub URL leaves nothing to compare: annotate
    # as before.
    # fi_repo_id (lib/repo-id.sh) is the CLI's own origin-to-slug rule, so the
    # check here and the slug written into annotations cannot drift.
    if [[ -f "$lib_dir/repo-id.sh" ]]; then
      # shellcheck source=../lib/repo-id.sh
      source "$lib_dir/repo-id.sh"
      if origin_slug="$(fi_repo_id 2>/dev/null)"; then
        nocase_was=0
        shopt -q nocasematch && nocase_was=1
        shopt -s nocasematch
        [[ "$pr_slug" == "$origin_slug" ]] || pr_num=""
        (( nocase_was )) || shopt -u nocasematch
      fi
    fi
  elif [[ "$stdout" =~ /pull/([0-9]+) ]]; then
    pr_num="${BASH_REMATCH[1]}"
  fi

  if [[ -n "$pr_num" ]]; then
    if [[ "${FOUND_ISSUES_AUTO_ANNOTATE:-on}" == "off" ]]; then
      legacy_out="$(legacy_pr_prompt "$pr_num")"
      [[ -n "$legacy_out" ]] && ctx+="$legacy_out"$'\n\n'
    else
      # stderr carries one note worth keeping: the PR's file list came back
      # incomplete (lib/annotate.sh fi_pr_touched_files). Everything else
      # stays discarded, as before.
      note_f="$(mktemp "${TMPDIR:-/tmp}/fi-pr-note.XXXXXX" 2>/dev/null)" || note_f=/dev/null
      hook_auto_run "$note_f" annotate-pr "$pr_num" --hook-auto
      out="$HA_OUT" rc="$HA_RC"
      [[ -n "$HA_ALT" ]] && ctx+="$(skew_note)"$'\n\n'
      pr_note="$(grep -F 'were not checked' "$note_f" 2>/dev/null || true)"
      [[ "$note_f" != /dev/null ]] && rm -f "$note_f"
      if [[ "$rc" -eq 0 && "$out" == *"Suggested"* ]]; then
        ctx+="## found-issues — PR #$pr_num produced annotation SUGGESTIONS

$out

These are (PR-auto: ...) tokens: recorded but NOT closing. A line-match means
the PR touched the defect's location, not that it fixed the defect. Confirm the
ones it genuinely fixes with the --pick command above; leave the rest alone."$'\n\n'
      elif [[ "$rc" -eq 3 ]]; then
        ctx+="## found-issues — PR #$pr_num needs annotation judgment

$out

Compare each candidate's symptom against what the PR actually changes, then run:
  found-issues annotate-pr $pr_num --pick <path:line>[,...]
(or --all only if the PR genuinely addresses every candidate). Entries the PR does not fix must NOT be annotated — they would false-flip to [fixed] on merge."
        ctx+=$'\n\n'
      elif [[ "$rc" -eq 2 ]]; then
        ctx+="$(skew_note)"$'\n\n'
        legacy_out="$(legacy_pr_prompt "$pr_num")"
        [[ -n "$legacy_out" ]] && ctx+="$legacy_out"$'\n\n'
      fi
      if [[ -n "$pr_note" ]]; then
        ctx+="## found-issues — PR #$pr_num file list is incomplete

$pr_note
Entries citing files past that list were not matched. If the PR fixes any, run:
  found-issues annotate-pr $pr_num --pick <path:line>[,...]"$'\n\n'
      fi
    fi
  fi
fi

# ============ route: git commit → annotate ============
# Evaluated independently of the pr-create route above (not `elif`/exit) so
# a chained `git commit -m x && gh pr create` runs both, and so a plain
# commit whose message happens to mention "gh pr create" still gets its
# own commit-annotation pass.
#
# The commit may have landed in ANOTHER repo than the one holding the ledger
# this route annotates (a `cd`/`pushd`, `git -C`, an earlier call that moved
# the shell, a `bash -c '...'` wrapper). The commit itself decides:
#   1. git prints "[branch abc1234] subject"; when that sha is in the tool
#      output it must exist in the ledger repo (cat-file), else the commit
#      landed elsewhere and nothing is annotated.
#   2. With no sha in the output, the directory the command ran in must be in
#      the ledger repo: the payload's `.cwd` (else this hook's cwd), moved by a
#      `cd`/`pushd` target and then a `git -C` target.

# commit_sha_from_output — the sha of the last "[branch sha] subject" line in
# the tool output ("" when absent or unparseable).
commit_sha_from_output() {
  local out line re='^\[[^]]*[[:space:]]([0-9a-f]{7,40})\]' found=""
  out="$(printf '%s' "$input" | jq -r '.tool_response | if type == "string" then . else (.stdout // "") end' 2>/dev/null || true)"
  while IFS= read -r line; do
    [[ "$line" =~ $re ]] && found="${BASH_REMATCH[1]}"
  done <<<"$out"
  printf '%s' "$found"
}

# unquote_dir <base> <raw target> — echo the absolute dir the target names
# relative to <base>; non-zero when it cannot be resolved (unexpanded
# variable, command substitution, missing dir).
unquote_dir() {
  local base="$1" target="$2"
  target="${target#[\"\']}"; target="${target%[\"\']}"
  case "$target" in
    "~") target="$HOME" ;;
    "~/"*) target="$HOME/${target#\~/}" ;;
  esac
  [[ -z "$target" || "$target" == *'$'* || "$target" == *'`'* ]] && return 1
  [[ "$target" == /* ]] || target="$base/$target"
  [[ -d "$target" ]] || return 1
  printf '%s' "$target"
}

commit_in_other_repo() {
  local base="$PWD" pc moved=0 re target
  pc="$(get_field '.cwd')"
  if [[ -n "$pc" ]]; then
    [[ -d "$pc" ]] && base="$pc" || return 0
  fi
  if [[ "$cmd_unquoted" =~ (^|[[:space:];\&|\(])(cd|pushd)[[:space:]]+.*git[[:space:]]+commit ]]; then
    re='(^|[[:space:];&|(])(cd|pushd)[[:space:]]+("[^"]*"|'"'"'[^'"'"']*'"'"'|[^[:space:];&|)]+)'
    [[ "$cmd" =~ $re ]] || return 0
    base="$(unquote_dir "$base" "${BASH_REMATCH[3]}")" || return 0
    moved=1
  fi
  re='git[[:space:]]+(-c[[:space:]]+[^[:space:]]+[[:space:]]+)*-C[[:space:]]+("[^"]*"|'"'"'[^'"'"']*'"'"'|[^[:space:];&|]+)([[:space:]]+[^;&|]*)?[[:space:]]commit([[:space:]]|$)'
  if [[ "$cmd" =~ $re ]]; then
    base="$(unquote_dir "$base" "${BASH_REMATCH[2]}")" || return 0
    moved=1
  fi
  [[ "$moved" -eq 0 && "$base" == "$PWD" ]] && return 1
  local here there
  here="$(git rev-parse --show-toplevel 2>/dev/null)" || return 0
  there="$(git -C "$base" rev-parse --show-toplevel 2>/dev/null)" || return 0
  [[ "$(cd "$here" && pwd -P)" != "$(cd "$there" && pwd -P)" ]]
}

# The route runs for `git commit` and for `git [-c k=v] [-C dir] commit`.
commit_sha=""
commit_route=0
if [[ "$cmd_unquoted" =~ (^|[^A-Za-z_])git[[:space:]]+((-c|-C)[[:space:]]+[^[:space:]]*[[:space:]]+)*commit($|[^-A-Za-z_]) ]]; then
  commit_route=1
  commit_sha="$(commit_sha_from_output)"
  if [[ -n "$commit_sha" ]]; then
    # The commit must exist in the ledger repo's object store...
    git cat-file -e "${commit_sha}^{commit}" 2>/dev/null || commit_route=0
    # ...and, when the directory it ran in is known, that directory must belong
    # to this checkout: a linked worktree shares the object store (the sha
    # exists here) but has its own ledger.
    [[ "$commit_route" -eq 1 ]] && commit_in_other_repo && commit_route=0
  elif commit_in_other_repo; then
    commit_route=0
  fi
fi
if [[ "$commit_route" -eq 1 ]]; then
  exit_code="$(get_field '.tool_response.exit_code')"
  # A missing exit_code counts as success (Claude Code's Bash tool_response
  # carries none), so a failed or no-op `git commit` would re-annotate the
  # previous HEAD. Remember the last HEAD this route handled (in the repo's
  # own git dir) and skip when HEAD has not moved.
  head_sha=""
  seen_file=""
  commit_seen=0
  if git rev-parse --git-dir >/dev/null 2>&1; then
    head_sha="$(git rev-parse "${commit_sha:-HEAD}^{commit}" 2>/dev/null)" || head_sha=""
    seen_file="$(git rev-parse --git-dir 2>/dev/null)/found-issues-last-head"
    if [[ -n "$head_sha" && -f "$seen_file" && "$(cat "$seen_file" 2>/dev/null)" == "$head_sha" ]]; then
      commit_seen=1
    fi
  fi
  if [[ ( -z "$exit_code" || "$exit_code" == "0" ) && "$commit_seen" -eq 0 ]] && git rev-parse --git-dir >/dev/null 2>&1; then
    [[ -n "$head_sha" ]] && printf '%s\n' "$head_sha" >"$seen_file" 2>/dev/null || true
    # Annotate the commit git printed (it may sit off HEAD); HEAD when the
    # output carried no sha.
    annotate_ref=HEAD
    [[ -n "$commit_sha" && -n "$head_sha" ]] && annotate_ref="$head_sha"
    if [[ "${FOUND_ISSUES_AUTO_ANNOTATE:-on}" == "off" ]]; then
      legacy_out="$(legacy_commit_prompt)"
      [[ -n "$legacy_out" ]] && ctx+="$legacy_out"$'\n\n'
    else
      hook_auto_run /dev/null annotate-commit "$annotate_ref" --hook-auto
      out="$HA_OUT" rc="$HA_RC"
      [[ -n "$HA_ALT" ]] && ctx+="$(skew_note)"$'\n\n'
      if [[ "$rc" -eq 0 && "$out" == *"Suggested"* ]]; then
        ctx+="## found-issues — this commit produced annotation SUGGESTIONS

$out

These are (commit-auto: ...) tokens: recorded but NOT closing. A line-match means
the commit touched the defect's location, not that it fixed the defect. Confirm
the ones it genuinely fixes with the --pick command above; leave the rest alone."$'\n\n'
      elif [[ "$rc" -eq 3 ]]; then
        ctx+="## found-issues — commit needs annotation judgment

$out

If this commit addresses any candidate, run the printed --pick command; otherwise ignore."
        ctx+=$'\n\n'
      elif [[ "$rc" -eq 2 ]]; then
        ctx+="$(skew_note)"$'\n\n'
        legacy_out="$(legacy_commit_prompt)"
        [[ -n "$legacy_out" ]] && ctx+="$legacy_out"$'\n\n'
      fi
    fi
  fi
fi

# ===== route: AUTOFIX-QUEUED / AUTOFIX-SWEEP-DUE → launcher A or B (v3 spec §4.2) =====
# The marker comes from `found-issues log` OUTPUT. Only ids whose item is
# still in queue/ count, so re-printed old markers (a cat of a log) do
# nothing. A gets one detached `autofix run` (it drains the queue); B gets
# one nudge per id. Inside a subagent (agent_id) or a fixer child nothing
# launches; the main session's Stop fallback picks those up.
if [[ "$input" == *AUTOFIX-QUEUED* || "$input" == *AUTOFIX-SWEEP-DUE* ]] \
    && [[ -f "$lib_dir/autofix-queue.sh" && -f "$lib_dir/autofix-hook.sh" ]]; then
  # shellcheck source=../lib/autofix-queue.sh
  source "$lib_dir/autofix-queue.sh"
  # shellcheck source=../lib/autofix-hook.sh
  source "$lib_dir/autofix-hook.sh"
  fi_afh_ids "$(printf '%s' "$input" | jq -r '.tool_response | if type == "string" then . else tostring end' 2>/dev/null || true)"
  if (( ${#FI_AFH_IDS[@]} > 0 )); then
    __fi_harness="$(fi_detect_harness 2>/dev/null || printf claude)"
    fi_afh_launcher "$__fi_harness" "$(get_field '.permission_mode')" "$(get_field '.agent_id')"
    if [[ "$FI_AFH_LAUNCHER" != none ]]; then
      fi_afh_now
      __fi_first=""
      for __fi_id in "${FI_AFH_IDS[@]}"; do
        fi_afh_item "$__fi_id" || continue
        # Launcher B requests a Claude subagent. Only use it for Claude
        # or auto items, even in a mixed batch of queue markers.
        __fi_launcher="$FI_AFH_LAUNCHER"
        if [[ "${AFI_engine_q:-}" != auto ]]; then
          case "$AFI_engine" in codex|agy) __fi_launcher=A ;; esac
        fi
        fi_afh_mark "$FI_AFH_ITEM" "$__fi_launcher" "$FI_AFH_NOW" || continue
        if [[ "$__fi_launcher" == B ]]; then
          ctx+="$(fi_afh_context_b "$__fi_id" "$FI_AFH_ITEM")"$'\n\n'
        elif [[ -z "$__fi_first" ]]; then
          __fi_first="$FI_AFH_ITEM"
        fi
      done
      if [[ -n "$__fi_first" ]]; then fi_afh_launch_a "$__fi_first" "$__fi_harness" "$FI_BIN" || true; fi
    fi
  fi
fi

# ============ route: PR state change → background sync ============
# Evaluated LAST and non-exclusively (no early exit): this route produces no
# ctx text of its own, so ordering it after the pr-create/git-commit routes
# above doesn't change what gets emitted — it only changes WHEN the
# background sync spawn happens relative to those two synchronous routes.
# That ordering matters: `found-issues annotate-pr`/`annotate-commit` above
# run to completion (writing docs/found-issues.md) before this script
# continues, so by the time this route spawns the detached background
# `found-issues sync`, sync sees the freshly written annotations instead of
# racing them — both sides do an atomic tmp-file-then-mv rewrite of the
# same ledger file, so a concurrent sync could otherwise read a stale copy
# or clobber the annotation update. Previously this route exited early
# (its own `exit 0`) on the theory that it never produces annotation
# output so it "can't shadow" the routes below it — true for output, but
# it also meant a chained `git commit -m fix && gh pr merge 7` or
# `gh pr create ... && gh pr merge N --auto` never reached the annotation
# routes at all, since they sat below this one's exit. Moving this route
# last and dropping its exit fixes that.
# T3 returns state=open while waiting for checks and null when the result
# couldn't be read back. Require a confirmed merge in this checkout's repo.
t3_merge_confirmed() (
  local origin_slug
  [[ -f "$lib_dir/repo-id.sh" ]] || return 1
  source "$lib_dir/repo-id.sh"
  origin_slug="$(fi_repo_id)" || return 1
  printf '%s' "$input" | jq -e --arg origin "$origin_slug" '
    .tool_response
    | if type == "string" then fromjson else . end
    | if type == "object" then select(.isError != true) | .structuredContent // .content // . else . end
    | if type == "array" then
        select(length == 1) | .[0] | select(.type == "text") | .text | fromjson
      else . end
    | select(.host == "github.com" and .state == "merged")
    | .repository | ascii_downcase == ($origin | ascii_downcase)
  ' >/dev/null 2>&1
)

if [[ "${FOUND_ISSUES_POST_PR_STATE:-on}" != "off" ]]; then
  if [[ "$cmd_unquoted" =~ (^|[[:space:];|&])gh[[:space:]]+pr[[:space:]]+(merge|close|reopen)([[:space:]]|$) ]] \
    || { (( t3_merge )) && t3_merge_confirmed; }; then
    if [[ -n "${FOUND_ISSUES_AUTOSYNC_CMD:-}" ]]; then
      ( bash -c "$FOUND_ISSUES_AUTOSYNC_CMD" >/dev/null 2>&1 & ) >/dev/null 2>&1
    else
      # No auto-archive in an unattended sync — see hooks/session-start.sh.
      ( FOUND_ISSUES_AUTO_ARCHIVE=off "$FI_BIN" sync >/dev/null 2>&1 & ) >/dev/null 2>&1
    fi
  fi
fi

[[ -n "$ctx" ]] && fi_emit_post_context "$ctx"
exit 0
