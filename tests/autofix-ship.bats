#!/usr/bin/env bats
# v3 auto-fix ship (spec §5 step 6, audit prompt-9).

load 'helpers'
load 'autofix-helpers'

setup() {
  fi_setup_tmp; fi_af_fixture; fi_use_standins
  export GH_MOCK_TRACE="$TMP/gh.trace"
  export GH_MOCK_PR_VIEW=$'7\t{"number":7,"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  fi_af_queue_fixture; ST="$FI_AF_ST"
  "$FI_BIN" autofix claim "$ID" >/dev/null
  WT="$REPO/.claude/worktrees/fi-autofix-$ID"
  BR="fi/autofix/src-calc-sh-1-$ID"
}
teardown() { fi_teardown_tmp; }

# ship only takes a verifier-approved tree (phase 3), so fixing includes verify.
fix_it() { sed -i.bak 's/ - / + /' "$WT/src/calc.sh"; rm -f "$WT/src/calc.sh.bak"; "$FI_BIN" autofix verify "$ID" >/dev/null; }

@test "autofix ship: commits the fix, pushes, opens the PR, hands it to merge-when-green" {
  fix_it
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"PR #7"* ]]
  git -C "$TMP/remote.git" rev-parse --verify -q "refs/heads/$BR"
  msg="$(git -C "$TMP/remote.git" log -1 --format=%s "$BR~1")"
  [ "$msg" = "fix: add subtracts (found-issues src/calc.sh:1)" ]
  grep -q '^pr create --repo foo/bar --base main --head '"$BR" "$GH_MOCK_TRACE"
  grep -q 'merge: merge-when-green' "$FI_AF_RUNS/$ID.log"
  ! grep -q -- '--auto' "$GH_MOCK_TRACE" || false
}

@test "autofix ship: a PR landing on the checkout's own branch annotates only the PR branch ledger" {
  fix_it
  [ "$(git branch --show-current)" = main ]
  "$FI_BIN" autofix ship "$ID"
  git -C "$TMP/remote.git" show "$BR:docs/found-issues.md" | grep -q 'add subtracts (fix: small) (PR: foo/bar#7)$'
  ! grep -q '(PR: foo/bar#7)' "$REPO/docs/found-issues.md" || false
  [ -z "$(git -C "$REPO" status --porcelain -- docs/found-issues.md)" ]
  grep -rq 'source ledger annotation skipped for src/calc.sh:1' "$FI_AF_RUNS"
}

@test "autofix ship: a PR landing on the checkout's own branch records the entry as in flight" {
  fix_it
  "$FI_BIN" autofix ship "$ID"
  [ "$(ls "$ST/inflight" | wc -l | tr -d ' ')" = 1 ]
  f="$ST/inflight/$(ls "$ST/inflight")"
  grep -q '^key=' "$f"
  grep -qx 'pr=7' "$f"
  grep -Eq '^ts=[0-9]+$' "$f"
}

@test "autofix ship: an entry in flight is not eligible again and a sweep skips it" {
  fix_it
  "$FI_BIN" autofix ship "$ID"
  entry="$(grep -m1 '^- \[open\]' docs/found-issues.md)"
  fi_af_context   # setup already sourced the CLI
  fi_entry_dedup_key_v "$entry" "$REPO"
  AFI_root="$REPO" AFI_key="$FI_KEY"
  rc=0; fi_af_eligible || rc=$?
  [ "$rc" -eq 1 ]
  [ "$FI_AF_WHY" = "fix in flight in PR #7" ]
  [ -z "$(fi_af_sweep_candidates docs/found-issues.md "$REPO" 10)" ]
  # a later log of the same entry does not queue a second spot fix
  rm -f "$ST"/queue/* "$ST"/running/*
  fi_af_queue_spot "$entry" >/dev/null
  [ -z "$(ls -A "$ST/queue")" ]
  [ -z "$(ls -A "$ST/running")" ]
}

@test "autofix ship: an in-flight record older than 14 days does not block" {
  fix_it
  "$FI_BIN" autofix ship "$ID"
  f="$ST/inflight/$(ls "$ST/inflight")"
  old=$(( $(date +%s) - 15 * 86400 ))
  sed -i.bak "s/^ts=.*/ts=$old/" "$f"; rm -f "$f.bak"
  entry="$(grep -m1 '^- \[open\]' docs/found-issues.md)"
  fi_af_context   # setup already sourced the CLI
  fi_entry_dedup_key_v "$entry" "$REPO"
  AFI_root="$REPO" AFI_key="$FI_KEY"
  fi_af_eligible
  [ -n "$(fi_af_sweep_candidates docs/found-issues.md "$REPO" 10)" ]
}

@test "autofix ship: a PR landing on another branch than the checkout's annotates both ledgers" {
  fix_it
  git switch -q -c elsewhere
  "$FI_BIN" autofix ship "$ID"
  git -C "$TMP/remote.git" show "$BR:docs/found-issues.md" | grep -q 'add subtracts (fix: small) (PR: foo/bar#7)$'
  grep -q 'add subtracts (fix: small) (PR: foo/bar#7)$' "$REPO/docs/found-issues.md"
}

@test "autofix ship: an entry that origin never saw annotates only the source ledger" {
  printf -- '- [open] 2026-10-02 src/calc.sh:1 — add ignores negatives (fix: small)\n' >> "$REPO/docs/found-issues.md"
  fi_af_context   # setup already sourced the CLI (a second source hits its readonly vars)
  fi_af_queue_spot "$(grep 'ignores negatives' docs/found-issues.md)" >/dev/null
  id2="$(ls "$ST/queue" | head -1)"
  "$FI_BIN" autofix release "$ID" --manual "test reshuffle" >/dev/null
  "$FI_BIN" autofix claim "$id2" >/dev/null
  wt2="$REPO/.claude/worktrees/fi-autofix-$id2"
  sed -i.bak 's/ - / + /' "$wt2/src/calc.sh"; rm -f "$wt2/src/calc.sh.bak"
  "$FI_BIN" autofix verify "$id2" >/dev/null
  run "$FI_BIN" autofix ship "$id2"
  [ "$status" -eq 0 ]
  br2="$(git -C "$TMP/remote.git" for-each-ref --format='%(refname:short)' "refs/heads/fi/autofix/*$id2")"
  [ "$(git -C "$TMP/remote.git" rev-list --count "main..$br2")" = 1 ]
  grep -q 'add ignores negatives (fix: small) (PR: foo/bar#7)$' "$REPO/docs/found-issues.md"
  # same file:line, different entry: left alone on both sides
  ! grep -q 'add subtracts .*(PR: foo/bar#7)' "$REPO/docs/found-issues.md" || false
  ! git -C "$TMP/remote.git" show "$br2:docs/found-issues.md" | grep -q '(PR: foo/bar#7)' || false
}

@test "autofix ship: ledger edits made in the worktree never reach the fix commit" {
  fix_it
  printf -- '- [open] 2026-10-03 junk.sh — child sync noise\n' >> "$WT/docs/found-issues.md"
  "$FI_BIN" autofix diff "$ID" > "$TMP/diff"
  ! grep -q 'child sync noise' "$TMP/diff" || false
  grep -qF '+add() { echo $(( $1 + $2 )); }' "$TMP/diff"
  "$FI_BIN" autofix ship "$ID"
  ! git -C "$TMP/remote.git" show "$BR~1" -- docs/found-issues.md | grep -q 'child sync noise' || false
  ! git -C "$TMP/remote.git" show "$BR:docs/found-issues.md" | grep -q 'child sync noise' || false
}

@test "autofix ship: red tests refuse to ship and push nothing" {
  fix_it
  sed -i.bak 's/ + / - /' "$WT/src/calc.sh"; rm -f "$WT/src/calc.sh.bak"   # broken again after approval
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 1 ]
  [[ "$output" == *"tests fail"* ]]
  ! git -C "$TMP/remote.git" rev-parse --verify -q "refs/heads/$BR" || false
  [ ! -s "$GH_MOCK_TRACE" ] || ! grep -q 'pr create' "$GH_MOCK_TRACE"
}

@test "autofix ship: the PR goes to merge-when-green, which merges a check-less PR pinned to its head" {
  fix_it
  export GH_MOCK_PR_MERGE=fail FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"merge-when-green"* ]]
  # the detached watcher inherited GH_MOCK_PR_MERGE=fail, so its merge call
  # exits 1 — the trace line proves it saw a check-less PR and tried to merge
  for _ in $(seq 1 40); do grep -q '^pr merge 7 --squash --repo foo/bar --match-head-commit abc123$' "$GH_MOCK_TRACE" && break; sleep 0.25; done
  grep -q '^pr merge 7 --squash --repo foo/bar --match-head-commit abc123$' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: waits on pending, merges on green, refuses red" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=2
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","statusCheckRollup":[{"conclusion":"","status":"IN_PROGRESS"}]}'
  run "$FI_BIN" autofix merge-when-green 7
  [ "$status" -eq 1 ]
  [[ "$output" == *"still pending"* ]]
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","statusCheckRollup":[{"conclusion":"FAILURE"}]}'
  run "$FI_BIN" autofix merge-when-green 7
  [ "$status" -eq 1 ]
  [[ "$output" == *"checks failed"* ]]
  [ ! -e "$ST/merged/7" ]
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[{"conclusion":"SUCCESS"},{"state":"SUCCESS"}]}'
  export FOUND_ISSUES_AUTOFIX_MERGE_POLLS=3
  run "$FI_BIN" autofix merge-when-green 7
  [ "$status" -eq 0 ]
  grep -q '^pr merge 7 --squash --repo foo/bar --match-head-commit abc123$' "$GH_MOCK_TRACE"
  [[ "$output" == *"merge unverified"* ]]
  [ ! -e "$ST/merged/7" ]
  export GH_MOCK_MERGE_STATE=MERGED
  run "$FI_BIN" autofix merge-when-green 7
  [ "$status" -eq 0 ]
  [ "$(cat "$ST/merged/7")" = 'foo/bar#7' ]
  unset GH_MOCK_MERGE_STATE
  rm "$ST/merged/7"
  export GH_MOCK_PR_VIEW=$'7\t{"state":"CLOSED","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7
  [ "$status" -eq 0 ]
  [ ! -e "$ST/merged/7" ]
  export GH_MOCK_PR_VIEW=$'7\t{"state":"MERGED","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7
  [ "$status" -eq 0 ]
  [ "$(cat "$ST/merged/7")" = 'foo/bar#7' ]
}

@test "autofix ship: a ledger the fixer deleted is restored, never shipped as a deletion" {
  fix_it
  rm "$WT/docs/found-issues.md"
  "$FI_BIN" autofix diff "$ID" > "$TMP/diff"
  ! grep -q 'deleted file' "$TMP/diff" || false
  "$FI_BIN" autofix ship "$ID"
  ! git -C "$TMP/remote.git" show --stat "$BR~1" | grep -q 'found-issues.md' || false
  git -C "$TMP/remote.git" show "$BR:docs/found-issues.md" | grep -q 'add subtracts'
}

@test "autofix ship: origin moving mid-run does not leak upstream changes into the diff" {
  fix_it
  git clone -q "$TMP/remote.git" "$TMP/other"
  (cd "$TMP/other" && git config user.email o@e.com && git config user.name O && echo up > upstream.txt && git add upstream.txt && git commit -qm up && git push -q origin main)
  git -C "$REPO" fetch -q origin
  "$FI_BIN" autofix diff "$ID" > "$TMP/diff"
  ! grep -q 'upstream.txt' "$TMP/diff" || false
  grep -qF '+add() { echo $(( $1 + $2 )); }' "$TMP/diff"
}

# kh2-midgar on Git for Windows, 2026-10-10: the fixer rewrote an untouched
# LF test block with CRLF and the verifier rejected an otherwise good fix.
@test "autofix diff: CRLF the fixer put into an LF file is stripped before tests and verify" {
  fix_it
  printf '%s\r\n' "$(cat "$WT/src/calc.sh")" > "$WT/src/calc.sh"
  awk '{ printf "%s\r\n", $0 }' "$WT/test.sh" > "$WT/test.sh.crlf" && cat "$WT/test.sh.crlf" > "$WT/test.sh" && rm "$WT/test.sh.crlf"
  grep -q $'\r' "$WT/test.sh"
  "$FI_BIN" autofix diff "$ID" > "$TMP/diff"
  ! grep -q $'\r' "$TMP/diff" || false
  ! grep -q 'test.sh' "$TMP/diff" || false
  grep -qF '+add() { echo $(( $1 + $2 )); }' "$TMP/diff"
  ! grep -q $'\r' "$WT/src/calc.sh" "$WT/test.sh" || false
}

@test "autofix diff: CRLF is kept in files that had it at base, and binary files are untouched" {
  printf 'a\r\nb\r\n' > crlf.txt
  printf 'x\000y\n' > blob.bin
  printf '#!/bin/sh\necho hi\n' > run.sh; chmod +x run.sh
  git add crlf.txt blob.bin run.sh && git commit -qm fixtures
  base="$(git rev-parse HEAD)"
  printf 'a\r\nc\r\n' > crlf.txt
  printf 'x\000z\r\n' > blob.bin
  printf '#!/bin/sh\r\necho bye\r\n' > run.sh
  fi_af_diff "$REPO" "$base" > "$TMP/diff"
  [ "$(od -An -c crlf.txt | tr -d ' \n')" = 'a\r\nc\r\n' ]
  [ "$(od -An -c blob.bin | tr -d ' \n')" = 'x\0z\r\n' ]
  [ "$(cat run.sh)" = $'#!/bin/sh\necho bye' ]
  [ -x run.sh ]
}

@test "autofix diff: a checkout git converts to CRLF itself keeps its CRLF" {
  printf 'one\n' > win.txt; printf 'two\n' > attr.txt
  printf 'attr.txt eol=crlf\n' > .gitattributes
  git add win.txt attr.txt .gitattributes && git commit -qm fixtures
  base="$(git rev-parse HEAD)"
  printf 'uno\r\n' > attr.txt
  fi_af_diff "$REPO" "$base" > /dev/null
  [ "$(od -An -c attr.txt | tr -d ' \n')" = 'uno\r\n' ]
  git config core.autocrlf true
  printf 'eins\r\n' > win.txt
  fi_af_diff "$REPO" "$base" > /dev/null
  [ "$(od -An -c win.txt | tr -d ' \n')" = 'eins\r\n' ]
}

# 3.6.0: agent-config #572, #576 and #592 were closed as duplicates of PRs an
# interactive session opened (or merged) for the same entries.
@test "autofix ship: an entry another open PR already fixes is retired stale, not shipped" {
  fix_it
  export GH_MOCK_PR_LIST='[{"number":571,"headRefName":"feat/wanda","files":[{"path":"docs/found-issues.md"}]},{"number":9,"headRefName":"fi/autofix/x"}]'
  export GH_MOCK_PR_DIFF='+- [open] 2026-10-01 src/calc.sh:1 — add subtracts (fix: small) (PR: foo/bar#571)'
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"Not shipped"*"fix in flight in PR #571"* ]]
  grep -q '^result=stale: fix in flight in PR #571$' "$ST/done/$ID"
  ! git -C "$TMP/remote.git" rev-parse --verify -q "refs/heads/$BR" || false
  ! grep -q '^pr create' "$GH_MOCK_TRACE" || false
  ! grep -q '^pr diff 9 ' "$GH_MOCK_TRACE" || false
}

@test "autofix ship: an entry fixed on the base meanwhile is retired stale, not shipped" {
  fix_it
  sed -i.bak 's/^- \[open\] \(.*add subtracts (fix: small)\)$/- [fixed] \1 (PR: foo\/bar#587) (fixed: 2026-10-10)/' docs/found-issues.md
  rm -f docs/found-issues.md.bak
  grep -q '^- \[fixed\].*foo/bar#587' docs/found-issues.md
  git commit -qam "fixed by another session" && git push -q origin main
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  grep -q '^result=stale: fixed on main meanwhile$' "$ST/done/$ID"
  ! git -C "$TMP/remote.git" rev-parse --verify -q "refs/heads/$BR" || false
}

@test "autofix ship: an entry deferred on the base meanwhile still ships" {
  fix_it
  sed -i.bak 's/^- \[open\] \(.*add subtracts (fix: small)\)$/- [deferred] \1 (reason: later)/' docs/found-issues.md
  rm -f docs/found-issues.md.bak
  git commit -qam "deferred meanwhile" && git push -q origin main
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"PR #7"* ]]
}

@test "autofix ship: every gh call names the origin repo" {
  fix_it
  "$FI_BIN" autofix ship "$ID"
  grep -q '^pr create .*--repo foo/bar' "$GH_MOCK_TRACE"
  for _ in $(seq 1 40); do grep -q '^pr merge 7 ' "$GH_MOCK_TRACE" && break; sleep 0.25; done
  grep -q '^pr merge 7 --squash --repo foo/bar' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: no checks on one look is not enough to merge (a repo with no CI)" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=1
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" 2>/dev/null || false
  export FOUND_ISSUES_AUTOFIX_MERGE_POLLS=3
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  grep -q '^pr merge 7 --squash --repo foo/bar --match-head-commit abc123$' "$GH_MOCK_TRACE"
}

@test "autofix ship: an entry fixed meanwhile in a recased base ledger is retired stale (#164)" {
  fix_it
  mkdir -p Docs
  git mv docs/found-issues.md Docs/Found-Issues.md
  sed -i.bak 's/^- \[open\] \(.*add subtracts (fix: small)\)$/- [fixed] \1 (PR: foo\/bar#587) (fixed: 2026-10-10)/' Docs/Found-Issues.md
  rm -f Docs/Found-Issues.md.bak
  git add Docs/Found-Issues.md
  git commit -qm "fixed by another session, ledger recased" && git push -q origin main
  git -C "$TMP/remote.git" cat-file -e "main:Docs/Found-Issues.md"
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  grep -q '^result=stale: fixed on main meanwhile$' "$ST/done/$ID"
  ! git -C "$TMP/remote.git" rev-parse --verify -q "refs/heads/$BR" || false
}

# 3.13.1 (dougtv #317/#318, 2026-11-27): a self-merge must never beat the checks.

@test "autofix merge-when-green: an empty check list in a repo with workflows never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  export GH_MOCK_WORKFLOWS="test.yml"
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [[ "$output" == *"has CI but no checks"* ]]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: an empty list with a check suite that has runs never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  export GH_MOCK_CHECK_SUITES=1
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

# Live shape (AltDoug/notebook, 2026-11-29): total_count 1, app
# cloudflare-workers-and-pages, status queued, conclusion null,
# latest_check_runs_count 0, and no .github/workflows (404).
@test "autofix merge-when-green: only placeholder suites with no runs and no workflows is a repo with no CI, and merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  export GH_MOCK_PLACEHOLDER_SUITES=1
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit abc123' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: a placeholder suite beside workflow files is still CI and never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  export GH_MOCK_PLACEHOLDER_SUITES=1 GH_MOCK_WORKFLOWS="test.yml"
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: a CI lookup that fails is not proof of no CI" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[]}'
  mkdir -p "$TMP/failgh"
  printf '#!/usr/bin/env bash\n[ "$1" = api ] && { echo "gh: rate limit (HTTP 403)" >&2; exit 1; }\nexec "%s/tests/bin-shims/gh" "$@"\n' "$TEST_REPO_ROOT" > "$TMP/failgh/gh"
  chmod +x "$TMP/failgh/gh"
  PATH="$TMP/failgh:$PATH" run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: pending checks never merge" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[{"conclusion":"","status":"QUEUED"}]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

# 3.13.1 review round: no --auto anywhere, and a green must be settled.

# A gh whose `pr view` answers from $TMP/looks, one "<sha> <conclusion>" row
# per look (the last row repeats; a blank conclusion = an empty check list).
# Driven by a counter file, never by timing. Everything else goes to the shim.
looks_gh() {
  mkdir -p "$TMP/lookbin"
  printf '%s\n' "$@" >"$TMP/looks"
  : >"$TMP/look.n"
  cat >"$TMP/lookbin/gh" <<'SH'
#!/usr/bin/env bash
if [[ "$1 $2" == "pr view" && " $* " == *" autoMergeRequest "* ]]; then
  printf '%s\n' "$*" >>"$GH_MOCK_TRACE"
  printf '%s\n' "${LOOK_AUTO:-true}"; exit 0
fi
# A state-only confirmation after merge is not another CI poll.
if [[ "$1 $2" == "pr view" && " $* " == *" --json state --jq .state "* ]]; then echo MERGED; exit 0; fi
if [[ "$1 $2" == "pr view" ]]; then
  printf '%s\n' "$*" >>"$GH_MOCK_TRACE"
  n=$(( $(cat "$LOOK_N" 2>/dev/null || echo 0) + 1 )); printf '%s' "$n" >"$LOOK_N"
  row="$(sed -n "${n}p" "$LOOKS")"; [[ -n "$row" ]] || row="$(tail -n 1 "$LOOKS")"
  read -r sha concl <<<"$row"
  jf=""; prev=""; for a in "$@"; do [[ "$prev" == --jq ]] && jf="$a"; prev="$a"; done
  jq -nc --arg s "$sha" --arg c "$concl" '{state:"OPEN",headRefOid:$s,statusCheckRollup:(if $c=="" then [] else [{conclusion:$c}] end)}' | jq -r "$jf"
  exit 0
fi
exec "$LOOK_SHIM" "$@"
SH
  chmod +x "$TMP/lookbin/gh"
  export LOOKS="$TMP/looks" LOOK_N="$TMP/look.n" LOOK_SHIM="$TEST_REPO_ROOT/tests/bin-shims/gh"
  export PATH="$TMP/lookbin:$PATH"
}

merges() { grep -c '^pr merge' "$GH_MOCK_TRACE" || true; }

@test "autofix ship: never arms --auto" {
  fix_it
  run "$FI_BIN" autofix ship "$ID"
  [ "$status" -eq 0 ]
  [[ "$output" == *"merge-when-green"* ]]
  grep -q 'merge: merge-when-green' "$FI_AF_RUNS/$ID.log"
  ! grep -q -- '--auto' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: one green look does not merge, two looks of the same head do" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=1
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 0 ]
  export FOUND_ISSUES_AUTOFIX_MERGE_POLLS=2
  : >"$LOOK_N"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
}

@test "autofix merge-when-green: the merge is pinned to the head it saw green (--match-head-commit)" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=2
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit aaa111' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: a green followed by a different head starts over" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=2
  looks_gh "aaa111 SUCCESS" "bbb222 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 0 ]
  export FOUND_ISSUES_AUTOFIX_MERGE_POLLS=3
  looks_gh "aaa111 SUCCESS" "bbb222 SUCCESS" "bbb222 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit bbb222' "$GH_MOCK_TRACE"
  ! grep -q 'match-head-commit aaa111' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: a green rollup with a run for that head still going does not merge" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=5
  export GH_MOCK_RUNS='[{"databaseId":11,"workflowName":"ci","status":"in_progress","conclusion":null}]'
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 0 ]
  grep -q '^run list --repo foo/bar --commit aaa111' "$GH_MOCK_TRACE"
  export GH_MOCK_RUNS='[{"databaseId":11,"workflowName":"ci","status":"completed","conclusion":"success"}]'
  : >"$LOOK_N"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
}

@test "autofix merge-when-green: an empty list with workflow files never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=6
  export GH_MOCK_WORKFLOWS="test.yml"
  looks_gh "aaa111"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 0 ]
}

@test "autofix merge-when-green: an empty list whose check-suites lookup errors never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=6
  export GH_MOCK_CHECK_SUITES=error   # workflows answers 404 (none)
  looks_gh "aaa111"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 0 ]
  grep -q 'check-suites' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: a repo with no CI (404 on workflows and check-suites) still merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=3
  looks_gh "aaa111"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit aaa111' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: the default wait is 180 looks" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0
  unset FOUND_ISSUES_AUTOFIX_MERGE_POLLS
  looks_gh "aaa111 PENDING"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [[ "$output" == *"still pending after 180 checks"* ]]
}

@test "autofix merge-when-green: with CI, an empty list waits for the checks, then merges once they read green twice" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=8
  export GH_MOCK_WORKFLOWS="test.yml"
  looks_gh "aaa111" "aaa111" "aaa111" "aaa111 PENDING" "aaa111 SUCCESS" "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
  [ "$(cat "$LOOK_N")" -eq 6 ]
}

# 3.13.1 second review round.

# A gh in front of looks_gh: `pr merge --squash` is refused with $WRAP_MERGE_ERR
# for the first $WRAP_MERGE_FAILS calls (a counter file, no timing), and
# `run list` fails when WRAP_RUNS_FAIL is set. Everything else goes to looks_gh.
wrap_gh() {
  mkdir -p "$TMP/wrapbin"
  : >"$TMP/wrap.n"
  cat >"$TMP/wrapbin/gh" <<'SH'
#!/usr/bin/env bash
if [[ "$1 $2" == "pr merge" && " $* " == *" --squash "* ]]; then
  printf '%s\n' "$*" >>"$GH_MOCK_TRACE"
  n=$(( $(cat "$WRAP_N") + 1 )); printf '%s' "$n" >"$WRAP_N"
  if (( n <= ${WRAP_MERGE_FAILS:-0} )); then printf '%s\n' "$WRAP_MERGE_ERR" >&2; exit 1; fi
  exit 0
fi
if [[ "$1 $2" == "run list" && -n "${WRAP_RUNS_FAIL:-}" ]]; then
  printf '%s\n' "$*" >>"$GH_MOCK_TRACE"; echo "gh: HTTP 502" >&2; exit 1
fi
exec "$WRAP_INNER" "$@"
SH
  chmod +x "$TMP/wrapbin/gh"
  export WRAP_N="$TMP/wrap.n" WRAP_INNER="$TMP/lookbin/gh"
  export PATH="$TMP/wrapbin:$PATH"
}

@test "autofix merge-when-green: a merge refused because the head moved starts over and merges the new head" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=10
  looks_gh "aaa111 SUCCESS" "aaa111 SUCCESS" "bbb222 SUCCESS" "bbb222 SUCCESS"
  wrap_gh
  export WRAP_MERGE_FAILS=1 WRAP_MERGE_ERR="Head branch was modified. Review and try the merge again."
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 2 ]
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit aaa111' "$GH_MOCK_TRACE"
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit bbb222' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green: any other refused merge still ends the watch, with the reason kept" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=10
  looks_gh "aaa111 SUCCESS"
  wrap_gh
  export WRAP_MERGE_FAILS=9 WRAP_MERGE_ERR="Pull request is not mergeable: review required"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 1 ]
}

@test "autofix merge-when-green: why a watch gave up is on the item and shown by autofix status" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=2
  cp "$ST/running/$ID" "$ST/done/$ID"
  printf 'pr=7\nresult=PR #7 opened\nfinished=%s\n' "$(date +%s)" >>"$ST/done/$ID"
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[{"conclusion":"","status":"QUEUED"}]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  grep -q '^merge_stop=checks still pending after 2 looks$' "$ST/done/$ID"
  run "$FI_BIN" autofix status
  [[ "$output" == *"merge watcher stopped: checks still pending after 2 looks"* ]]
}

@test "autofix merge-when-green: a refused merge's reason is on the item" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=10
  cp "$ST/running/$ID" "$ST/done/$ID"
  printf 'pr=7\nresult=PR #7 opened\n' >>"$ST/done/$ID"
  looks_gh "aaa111 SUCCESS"
  wrap_gh
  export WRAP_MERGE_FAILS=9 WRAP_MERGE_ERR="Pull request is not mergeable: review required"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  grep -q '^merge_stop=gh refused the merge: Pull request is not mergeable: review required$' "$ST/done/$ID"
}

@test "autofix merge-when-green: a run lookup that fails is busy, never settled" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=6
  looks_gh "aaa111 SUCCESS"
  wrap_gh
  export WRAP_RUNS_FAIL=1
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 0 ]
  grep -q '^run list' "$GH_MOCK_TRACE"
  unset WRAP_RUNS_FAIL
  : >"$LOOK_N"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
}

@test "autofix merge-when-green: a green read with no head sha never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=5
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","statusCheckRollup":[{"conclusion":"SUCCESS"}]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: an empty list in a repo with no CI but no head sha never merges" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=5
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

@test "autofix merge-when-green: a second plain watcher for the same PR exits 0 at once while the first is alive" {
  export FOUND_ISSUES_AUTOFIX_MERGE_POLLS=60 FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=1
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[{"conclusion":"","status":"QUEUED"}]}'
  "$FI_BIN" autofix merge-when-green 7 --repo foo/bar >"$TMP/w1.out" 2>&1 3>&- &
  W1="$!"
  for _ in $(seq 1 40); do grep -q '^pr view' "$GH_MOCK_TRACE" 2>/dev/null && break; sleep 0.25; done
  grep -q '^pr view' "$GH_MOCK_TRACE"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  kill -0 "$W1" || { kill -9 "$W1" 2>/dev/null; false; }
  kill -9 "$W1" 2>/dev/null || true
  [ "$status" -eq 0 ]
  [[ "$output" == *"already guarded"* ]]
}

# An older version armed these PRs with --auto and spawned a --guard watcher.

@test "autofix merge-when-green --guard: turns auto-merge off before its first look, then merges only a settled green" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar --guard
  [ "$status" -eq 0 ]
  [ "$(grep -n '^pr merge 7 --disable-auto --repo foo/bar$' "$GH_MOCK_TRACE" | head -1 | cut -d: -f1)" -lt "$(grep -n '^pr view 7 .*--json state' "$GH_MOCK_TRACE" | head -1 | cut -d: -f1)" ]
  ! grep -q -- 'pr merge 7 --auto' "$GH_MOCK_TRACE" || false
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit aaa111' "$GH_MOCK_TRACE"
}

@test "autofix merge-when-green --guard: when auto-merge cannot be turned off it stops without merging" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4 GH_MOCK_DISARM=fail
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar --guard
  [ "$status" -eq 1 ]
  [[ "$output" == *"turning auto-merge off failed"* ]]
  ! grep -q -- '--squash' "$GH_MOCK_TRACE" || false
  ! grep -q '^pr view 7 .*--json state' "$GH_MOCK_TRACE" || false
}

@test "autofix disarm-auto: lists open auto-fix PRs that still have auto-merge on and changes nothing" {
  export GH_MOCK_PR_LIST='[{"number":7,"headRefName":"fi/autofix/a","autoMergeRequest":{"mergeMethod":"SQUASH"}},{"number":8,"headRefName":"fi/autofix/b","autoMergeRequest":null},{"number":9,"headRefName":"feat/x","autoMergeRequest":{"mergeMethod":"SQUASH"}},{"number":10,"headRefName":"fi/sweep/20261129-20482","autoMergeRequest":{"mergeMethod":"SQUASH"}}]'
  run "$FI_BIN" autofix disarm-auto
  [ "$status" -eq 0 ]
  [[ "$output" == *"PR #7: auto-merge is on"* ]]
  [[ "$output" == *"PR #10: auto-merge is on"* ]]
  [[ "$output" != *"PR #8"* && "$output" != *"PR #9"* ]]
  ! grep -q '^pr merge' "$GH_MOCK_TRACE" || false
}

@test "autofix disarm-auto --apply: turns auto-merge off on each of them, and only them" {
  export GH_MOCK_PR_LIST='[{"number":7,"headRefName":"fi/autofix/a","autoMergeRequest":{"mergeMethod":"SQUASH"}},{"number":8,"headRefName":"fi/autofix/b","autoMergeRequest":null},{"number":9,"headRefName":"feat/x","autoMergeRequest":{"mergeMethod":"SQUASH"}}]'
  run "$FI_BIN" autofix disarm-auto --apply
  [ "$status" -eq 0 ]
  grep -qx 'pr merge 7 --disable-auto --repo foo/bar' "$GH_MOCK_TRACE"
  [ "$(grep -c -e '--disable-auto' "$GH_MOCK_TRACE")" -eq 1 ]
  ! grep -Eq '^pr merge (8|9) ' "$GH_MOCK_TRACE" || false
}

# 3.13.1 third review round.

# A live process whose command line names a merge-when-green for PR $1 of foo/bar.
fake_watcher() { bash -c 'sleep 60; :' merge-when-green "$1" --repo foo/bar & FAKE="$!"; }
lock_path() { printf '%s' "$FOUND_ISSUES_STATE_DIR/autofix/guards/foo__bar#7.lock"; }
reap_fake() { kill -9 "$FAKE" 2>/dev/null || true; wait "$FAKE" 2>/dev/null || true; }

@test "merge lock: an old-format lock held by a live watcher of this PR is taken over, and that old watcher is stopped" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  looks_gh "aaa111 SUCCESS"
  fake_watcher 7
  mkdir -p "$(dirname "$(lock_path)")"; ln -s "$FAKE" "$(lock_path)"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  rc=0; wait "$FAKE" 2>/dev/null || rc=$?
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
  [ "$rc" -eq 143 ]
}

@test "merge lock: a current-format lock held by a live matching watcher still blocks a second one" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  looks_gh "aaa111 SUCCESS"
  fake_watcher 7
  mkdir -p "$(dirname "$(lock_path)")"; ln -s "v2:$FAKE" "$(lock_path)"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  kill -0 "$FAKE"
  reap_fake
  [ "$status" -eq 0 ]
  [[ "$output" == *"already guarded"* ]]
  [ "$(merges)" -eq 0 ]
}

@test "merge lock: a live pid whose command is a watcher for another PR does not block, and is left alone" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4
  looks_gh "aaa111 SUCCESS"
  fake_watcher 8
  mkdir -p "$(dirname "$(lock_path)")"; ln -s "v2:$FAKE" "$(lock_path)"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
  rm -f "$(lock_path)"; ln -s "$FAKE" "$(lock_path)"
  : >"$GH_MOCK_TRACE"; : >"$LOOK_N"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  kill -0 "$FAKE" || { reap_fake; false; }
  reap_fake
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 1 ]
}

@test "autofix disarm-auto --apply: turns auto-merge off on each listed PR and starts one watcher for each" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=20
  export GH_MOCK_PR_LIST='[{"number":7,"headRefName":"fi/autofix/a","autoMergeRequest":{"mergeMethod":"SQUASH"}},{"number":10,"headRefName":"fi/autofix/c","autoMergeRequest":{"mergeMethod":"SQUASH"}},{"number":8,"headRefName":"fi/autofix/b","autoMergeRequest":null}]'
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix disarm-auto --apply
  [ "$status" -eq 0 ]
  grep -qx 'pr merge 7 --disable-auto --repo foo/bar' "$GH_MOCK_TRACE"
  grep -qx 'pr merge 10 --disable-auto --repo foo/bar' "$GH_MOCK_TRACE"
  for _ in $(seq 1 300); do
    [ "$(grep -c -e '--squash' "$GH_MOCK_TRACE")" -ge 2 ] && break
    sleep 0.1
  done
  grep -q '^pr merge 7 --squash --repo foo/bar' "$GH_MOCK_TRACE"
  grep -q '^pr merge 10 --squash --repo foo/bar' "$GH_MOCK_TRACE"
  ! grep -q '^pr merge 8 ' "$GH_MOCK_TRACE" || false
  [ "$(grep -c -e '--squash' "$GH_MOCK_TRACE")" -eq 2 ]
}

@test "autofix merge-when-green --guard: a PR without auto-merge is not disabled and the watcher carries on" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=4 LOOK_AUTO=false
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar --guard
  [ "$status" -eq 0 ]
  ! grep -q -- '--disable-auto' "$GH_MOCK_TRACE" || false
  grep -qx 'pr merge 7 --squash --repo foo/bar --match-head-commit aaa111' "$GH_MOCK_TRACE"
}

# One refusal text: watch goes on (a second merge happens) or ends (one merge).
refusal_keeps_waiting() {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=10
  looks_gh "aaa111 SUCCESS"
  wrap_gh
  export WRAP_MERGE_FAILS=1 WRAP_MERGE_ERR="$1"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
}

@test "autofix merge-when-green: GitHub's 'Base branch was modified' refusal keeps waiting" {
  refusal_keeps_waiting "Base branch was modified. Review and try the merge again."
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 2 ]
}

@test "autofix merge-when-green: gh's base branch policy refusal keeps waiting, in any case" {
  refusal_keeps_waiting "X Pull request #7 is not mergeable: the base branch policy prohibits the merge."
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 2 ]
}

@test "autofix merge-when-green: the GraphQL protected-branch and required-status-check refusals keep waiting" {
  refusal_keeps_waiting "GraphQL: Protected branch rules not configured for this branch (mergePullRequest)"
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 2 ]
  : >"$GH_MOCK_TRACE"; : >"$LOOK_N"; : >"$WRAP_N"
  refusal_keeps_waiting "GraphQL: 3 of 3 required status checks are expected. (mergePullRequest)"
  [ "$status" -eq 0 ]
  [ "$(merges)" -eq 2 ]
}

@test "autofix merge-when-green: a refusal that never clears ends at the poll limit and says what gh said" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=8
  cp "$ST/running/$ID" "$ST/done/$ID"; printf 'pr=7\nresult=PR #7 opened\n' >>"$ST/done/$ID"
  looks_gh "aaa111 SUCCESS"
  wrap_gh
  export WRAP_MERGE_FAILS=99 WRAP_MERGE_ERR="the base branch policy prohibits the merge"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  grep -q '^merge_stop=gh kept refusing the merge.*base branch policy prohibits the merge' "$ST/done/$ID"
}

@test "autofix merge-when-green: an unknown refusal text still ends the watch" {
  refusal_keeps_waiting "something nobody has seen before"
  [ "$status" -eq 1 ]
  [ "$(merges)" -eq 1 ]
}

@test "merge note: the stored reason is one line" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=10
  mv "$ST/running/$ID" "$ST/done/$ID"; printf 'pr=7\nresult=PR #7 opened\n' >>"$ST/done/$ID"
  looks_gh "aaa111 SUCCESS"
  wrap_gh
  export WRAP_MERGE_FAILS=9 WRAP_MERGE_ERR=$'first line\nsecond line'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ "$(grep -c '^merge_stop=' "$ST/done/$ID")" -eq 1 ]
  grep -q '^merge_stop=gh refused the merge: first line second line$' "$ST/done/$ID"
  ! grep -q '^second line' "$ST/done/$ID" || false
}

@test "merge note: a fast watcher never overwrites the running job's final result" {
  fi_af_item_set "$ST/running/$ID" pr 7
  # Let the run finish between the watcher's read and write. A write to
  # running/ from an old snapshot would erase result and finished.
  finish_run() {
    printf 'result=shipped: PR #7, 2 fixed\nfinished=1234567890\n' >>"$ST/running/$ID"
    command mv "$ST/running/$ID" "$ST/done/$ID"
  }
  sleep() { finish_run; }
  mv() {
    if [[ "$2" == "$ST/running/$ID" ]]; then finish_run; touch "$TMP/wrote-running"; fi
    command mv "$@"
  }
  _fi_af_mwg_note 7 foo/bar "checks pending"
  [ ! -e "$TMP/wrote-running" ]
  [ ! -e "$ST/running/$ID" ]
  grep -Fx 'result=shipped: PR #7, 2 fixed' "$ST/done/$ID"
  grep -Fx 'finished=1234567890' "$ST/done/$ID"
  grep -Fx 'merge_stop=checks pending' "$ST/done/$ID"
}

@test "merge note: an item that already finished is not recreated under running/" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=2
  mv "$ST/running/$ID" "$ST/done/$ID"; printf 'pr=7\nresult=PR #7 opened\n' >>"$ST/done/$ID"
  export GH_MOCK_PR_VIEW=$'7\t{"state":"OPEN","headRefOid":"abc123","statusCheckRollup":[{"conclusion":"","status":"QUEUED"}]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 1 ]
  [ ! -e "$ST/running/$ID" ]
  grep -q '^merge_stop=checks still pending' "$ST/done/$ID"
  # an item that is nowhere: nothing is created
  rm -f "$ST/done/$ID"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ ! -e "$ST/running/$ID" ] && [ ! -e "$ST/done/$ID" ]
}

@test "item writers: the temp file is dot-named, so no done/* or running/* glob can see it" {
  mv "$ST/running/$ID" "$ST/done/$ID"
  seen="$TMP/during"; : >"$seen"
  mv() { ls -A "$ST/done" >>"$seen"; command mv "$@"; }
  fi_af_item_set "$ST/done/$ID" merge_stop "x"
  fi_af_item_write "$ST/done/w" "a=1"
  unset -f mv
  grep -q 'tmp' "$seen"
  for f in "$ST"/done/*; do [[ "$f" != *.tmp.* ]]; done
  ! grep -E '^[^.].*tmp' "$seen" || false
}

@test "merge note: a stop reason is cleared once a later watcher merges the PR or sees it merged" {
  export FOUND_ISSUES_AUTOFIX_MERGE_SLEEP=0 FOUND_ISSUES_AUTOFIX_MERGE_POLLS=6
  mv "$ST/running/$ID" "$ST/done/$ID"; printf 'pr=7\nresult=PR #7 opened\nmerge_stop=checks failed\n' >>"$ST/done/$ID"
  looks_gh "aaa111 SUCCESS"
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  ! grep -q '^merge_stop=.' "$ST/done/$ID" || false
  run "$FI_BIN" autofix status
  [[ "$output" != *"merge watcher stopped"* ]]
}

@test "merge note: a stop reason is cleared when a later watcher sees the PR already merged" {
  mv "$ST/running/$ID" "$ST/done/$ID"; printf 'pr=7\nresult=PR #7 opened\nmerge_stop=checks failed\n' >>"$ST/done/$ID"
  export GH_MOCK_PR_VIEW=$'7\t{"state":"MERGED","headRefOid":"abc123","statusCheckRollup":[]}'
  run "$FI_BIN" autofix merge-when-green 7 --repo foo/bar
  [ "$status" -eq 0 ]
  ! grep -q '^merge_stop=.' "$ST/done/$ID" || false
}
