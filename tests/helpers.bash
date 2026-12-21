#!/usr/bin/env bash
# tests/helpers.bash — shared bats helpers
#
# Source from each .bats file: `load 'helpers'`

# Resolve the repo root (one level up from tests/)
TEST_REPO_ROOT="$( cd "$( dirname "${BASH_SOURCE[0]}" )/.." && pwd )"

export FI_BIN="$TEST_REPO_ROOT/bin/found-issues"
export FI_LIB_DIR="$TEST_REPO_ROOT/lib"
export FOUND_ISSUES_LIB_DIR="$FI_LIB_DIR"

# Default-off the segment auto-sync background spawn for tests that don't
# care about it. Otherwise any test that calls `found-issues status
# --format=segment` triggers a backgrounded `found-issues sync` whose
# subprocess can outlive the test and hold open handles to the tmpdir —
# bats teardown's `rm -rf $TMP` then fails with "Device or resource busy"
# on Windows runners (observed in CI run 25743626711 / PR #86). Tests that
# explicitly exercise the autosync path opt back in via `unset` in their
# setup() (see tests/cli-status-autosync.bats).
export FOUND_ISSUES_SEGMENT_AUTOSYNC=off

# Segment renders write a cache (lib/segment-cache.sh) under the cache dir;
# keep it out of the real ~/.cache. Tests that inspect it set their own.
# One per test (BATS_TEST_TMPDIR exists when this file loads): auto-fix keeps
# its run logs there (FI_AF_RUNS), and tests running in parallel (bats
# --jobs) shared and mixed one another's logs.
export FOUND_ISSUES_CACHE_DIR="${BATS_TEST_TMPDIR:-${BATS_RUN_TMPDIR:-${TMPDIR:-/tmp}}}/fi-test-cache"

# A HOME of its own for every test (ledger tests/helpers.bash:25): tests that
# kept the real one wrote the CLI's caches into the operator's ~/.cache, and
# shared them with every test running beside them. The XDG variables would
# point back outside it, so they go too; tests that need one set their own.
# Git identity for commits made without fi_init_git comes from this HOME's
# own .gitconfig (CI's global identity lived in the old HOME).
export HOME="${BATS_TEST_TMPDIR:-${BATS_RUN_TMPDIR:-${TMPDIR:-/tmp}}}/home"
mkdir -p "$HOME"
[[ -f "$HOME/.gitconfig" ]] \
  || printf '[user]\n\tname = Test\n\temail = test@example.com\n' > "$HOME/.gitconfig"
unset XDG_CACHE_HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME

# A suite started inside an auto-fix run inherits FOUND_ISSUES_AUTOFIX_CHILD=1,
# which makes session-start take its headless path and fails every test of
# the interactive one, and FI_AF_PID, which a test's claim records and its
# cancel then TERMs: the real run. Tests that want either set it themselves.
# A suite run from a Claude Code hook inherits CLAUDE_PROJECT_DIR, which the
# CLI prefers over the test's cwd, so list/status read the real ledger.
unset FOUND_ISSUES_AUTOFIX_CHILD FI_AF_PID CLAUDE_PROJECT_DIR
# Tests needing a particular interactive or headless entrypoint set it themselves.
unset CLAUDE_CODE_ENTRYPOINT AGENT_HARNESS ANTIGRAVITY_CONVERSATION_ID FOUND_ISSUES_HARNESS
# Auto engine detection sees any CODEX_* variable as a Codex session.
# Keep inherited host settings out of the fixture, including CODEX_HOME.
for fi_var in "${!CODEX_@}"; do unset "$fi_var"; done
unset fi_var
# a shell that exports either would turn the Stop block on in every test
unset FOUND_ISSUES_STOP_REMINDER FOUND_ISSUES_STOP_REMINDER_EVERY_TURN
# 3.13.0: a suite run by auto-fix inherits the held test slot and the applied
# niceness; tests of either start from neither.
unset FOUND_ISSUES_TEST_SLOT FOUND_ISSUES_NICED FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS FOUND_ISSUES_AUTOFIX_SLOT_POLL_SECS

# Ensure the CLI is executable (bats clones into a tempdir, may lose +x)
chmod +x "$FI_BIN" 2>/dev/null || true

# Make a temp directory and cd into it (per-test isolation).
# Adds a teardown that removes the dir.
fi_setup_tmp() {
  TMP="$(mktemp -d -t fi-test.XXXXXX)"
  cd "$TMP"
}

fi_teardown_tmp() {
  if [[ -n "${TMP:-}" && -d "$TMP" ]]; then
    cd /tmp
    # Bounded retry: on Windows a just-dispatched background autosync child
    # can still hold $TMP as its cwd, making the first rm fail with
    # "Device or resource busy"; the dir frees as soon as the child exits.
    local attempt
    for attempt in 1 2 3; do
      rm -rf "$TMP" 2>/dev/null && return 0
      sleep 1
    done
    rm -rf "$TMP"
  fi
}

# Initialize a git repo in the current dir, with a default identity.
fi_init_git() {
  git init -q -b main
  git config user.email "test@example.com"
  git config user.name "Test"
}

# Source a lib file by basename (e.g. fi_source_lib canonicalize).
fi_source_lib() {
  local name="$1"
  source "$FI_LIB_DIR/${name}.sh"
}

# Run the CLI; output captured by bats's $output / $status.
fi_run() {
  run "$FI_BIN" "$@"
}

# Strip ANSI escape codes from a string (for testing colored output).
fi_strip_ansi() {
  local input="$1"
  printf '%s' "$input" | sed -E $'s/\033\\[[0-9;]*[a-zA-Z]//g'
}

# Generate a sample valid found-issues.md (for parse/sync tests).
# Args: $1 = file path
fi_seed_sample() {
  local file="$1"
  mkdir -p "$(dirname "$file")"
  cat > "$file" <<'EOF'
# found-issues

Test fixture.

- [open] 2026-04-15 src/foo.py:42 — null check missing (suggested: add guard)
- [open] [!] 2026-04-20 src/auth.ts:88 — leaks token (suggested: redact)
- [open] 2026-04-25 workflow/shutdown — sigterm kills sessions silently
- [open] 2026-05-01 src/bar.py:99 — wrong type cast (PR: org/repo#42)
- [fixed] 2026-04-10 src/old.py:1 — fixed long ago (PR: org/repo#1) (fixed: 2026-04-12)
- [deferred] 2026-05-05 docs/README.md — outdated examples
EOF
}

# Seed a 2-entry ledger whose FINAL line carries NO trailing newline, plus the
# source files both entries cite (so sync's tombstone check stays quiet).
#
# `read` returns non-zero on a final partial line, so an unguarded
# `while IFS= read -r line` never runs its body for it and a rewrite silently
# drops that entry — the v2.2.1 data-loss bug (defer, sync, annotate-commit and
# promote-deferred each turned this 2-entry ledger into 1). Hand-edited ledgers
# and some editors produce exactly this shape.
#
# Args: $1 = status of the FIRST entry (default "open"; pass "deferred" for
# the promote-deferred path). The final entry is always [open].
fi_seed_no_trailing_newline() {
  local first_status="${1:-open}"
  mkdir -p docs src
  printf 'line1\nline2\n' > src/a.py
  printf 'line1\nline2\n' > src/b.py
  printf '# found-issues\n\n' > docs/found-issues.md
  printf -- '- [%s] 2026-08-11 src/a.py:1 — first entry\n' "$first_status" >> docs/found-issues.md
  printf -- '- [open] 2026-08-11 src/b.py:2 — final entry with no trailing newline' >> docs/found-issues.md
}

# Assert both entries seeded by fi_seed_no_trailing_newline survived the
# command under test. Counts entry lines rather than diffing, so a status flip
# on the first entry (open -> deferred/fixed) still passes.
#
# BOTH entries are named explicitly, not just the count and the final one: a
# rewrite that dropped entry 1 while duplicating entry 2 would satisfy a
# count-plus-final-entry check while having destroyed an entry.
fi_assert_both_entries_survived() {
  [ "$(grep -c '^- \[' docs/found-issues.md)" -eq 2 ]
  grep -q 'first entry' docs/found-issues.md
  grep -q 'final entry with no trailing newline' docs/found-issues.md
  # Exactly one of each -- a duplicate is data corruption too.
  [ "$(grep -c 'first entry' docs/found-issues.md)" -eq 1 ]
  [ "$(grep -c 'final entry with no trailing newline' docs/found-issues.md)" -eq 1 ]
}

# Activate the gh shim for this test by prepending bin-shims to PATH.
# Caller must set GH_MOCK_PR_VIEW / GH_MOCK_REPO_VIEW / GH_MOCK_AUTH as needed.
fi_use_gh_shim() {
  export PATH="$TEST_REPO_ROOT/tests/bin-shims:$PATH"
}

# Set up a fake GitHub repo for tests exercising sync's PR-check paths.
# Combines fi_init_git with: an empty initial commit, a github.com origin
# remote, origin/HEAD pointing at main, and FOUND_ISSUES_MODE=github-pr
# to short-circuit detect-mode (avoiding gh-shim/cache dependence).
#
# Caller-controllable: pass org/repo as $1 (default foo/bar) and branch as $2 (default main).
fi_init_github_repo() {
  local repo_slug="${1:-foo/bar}"
  local branch="${2:-main}"
  git checkout -q -b "$branch" 2>/dev/null || true
  git commit --allow-empty -q -m "init" 2>/dev/null || true
  git remote add origin "https://github.com/${repo_slug}.git" 2>/dev/null || true
  git symbolic-ref "refs/remotes/origin/HEAD" "refs/remotes/origin/${branch}" 2>/dev/null || true
  export FOUND_ISSUES_MODE=github-pr
}

# Emit a synthetic Claude Code statusline stdin JSON payload.
# Used by Layer 2 end-to-end tests and Layer 3 doctor runtime probe.
# Args: $1 = workspace.current_dir
fi_synthetic_stdin() {
  local dir="$1"
  printf '{"model":{"display_name":"Test"},"workspace":{"current_dir":"%s"},"session_id":"t","context_window":{"remaining_percentage":50}}' "$dir"
}

# Seed a ledger that an archive pass WOULD rewrite, plus a positive signal
# that sync itself ran: a [fixed] entry 45 days old (past the 30-day archive
# threshold) and an [open] entry citing a file git confirms was removed, which
# sync tombstones. Unattended syncs (SessionStart, segment autosync, the
# post-merge route) must flip the second entry yet leave the first in place —
# an archive pass there rewrites a tracked file in whatever checkout the
# session happens to sit in (v2.9.1). Caller must have run fi_init_git.
fi_seed_archive_bait() {
  FI_ARCHIVE_BAIT_OLD="$(date -v-45d +%Y-%m-%d 2>/dev/null || date -d '45 days ago' +%Y-%m-%d)"
  mkdir -p docs src
  printf 'x\n' > src/gone.py
  git add src/gone.py
  git commit -q -m "add gone.py"
  git rm -q src/gone.py
  git commit -q -m "delete gone.py"
  cat > docs/found-issues.md <<EOF2
# found-issues

- [fixed] $FI_ARCHIVE_BAIT_OLD src/old.py:1 — old bug (PR: org/repo#1) (fixed: $FI_ARCHIVE_BAIT_OLD)
- [open] $(date +%Y-%m-%d) src/gone.py — cites a deleted file
EOF2
}

# Wait (bounded) for a background sync to tombstone the bait entry.
fi_wait_for_bait_tombstone() {
  local _
  for _ in $(seq 1 40); do
    grep -q 'closure: tombstone' docs/found-issues.md 2>/dev/null && return 0
    sleep 0.25
  done
  return 1
}

# Sync ran (tombstone landed) and archived nothing.
fi_assert_synced_not_archived() {
  grep -q 'closure: tombstone' docs/found-issues.md
  grep -Fq "$FI_ARCHIVE_BAIT_OLD src/old.py:1" docs/found-issues.md
  [ ! -f docs/found-issues-archive.md ]
}

# Append a raw [open] entry to docs/found-issues.md, bypassing `log`. For
# fixtures that need an annotation already on the entry: `log` refuses a
# symptom ending in a closing annotation (audit cli-4), which is exactly the
# shape these tests start from.
# Args: $1 = "<location> — <symptom with annotations>"
fi_seed_entry() {
  mkdir -p docs
  printf -- '- [open] %s %s\n' "$(date +%Y-%m-%d)" "$1" >> docs/found-issues.md
}

# Per-ledger segment-autosync stamp (2.10.2+, lib/segment-cache.sh
# fi_autosync_stamp_path). Args: $1 = cache dir, $2 = ledger path (default
# $TMP/docs/found-issues.md, the path cmd_status resolves for --cwd "$TMP").
fi_autosync_ts() {
  local ledger="${2:-$(cd "$TMP" && pwd)/docs/found-issues.md}"
  printf '%s/segment-autosync/%s' "$1" "${ledger//[^A-Za-z0-9._-]/_}"
}

# A synthetic PR file list for the GH_MOCK_PR_VIEW / GH_MOCK_PR_FILES row
# convention (literal \n between paths). Args: $1 = file count, $2 = the
# 1-based position that is src/target.py (0 = none); every other slot is a
# generated gen/fN.txt.
fi_pr_file_list() {
  local count="$1" target="$2" i out=""
  for ((i = 1; i <= count; i++)); do
    if (( i == target )); then out+="src/target.py"; else out+="gen/f$i.txt"; fi
    (( i < count )) && out+='\n'
  done
  printf '%s' "$out"
}
