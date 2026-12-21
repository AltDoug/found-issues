#!/usr/bin/env bash
# Read-only outcome report. Compatible with Bash 3.2.

# Old watcher logs say "merged" even for a queued merge request. Trust only
# receipts written after observing MERGED, or an explicit, read-only lookup.
_fi_af_report_state() {
  local receipt="$1/merged/$3" saved="" answer
  if [[ -d "$1/merged" && ! -L "$1/merged" && -f "$receipt" && ! -L "$receipt" ]]; then
    saved="$(cat "$receipt" 2>/dev/null)" || saved=""
    if [[ "$saved" == "$2#$3" ]]; then printf MERGED; return; fi
  fi
  [[ "$4" == 1 ]] || return 0
  if answer="$(GH_PROMPT_DISABLED=1 gh pr view "$3" --repo "$2" --json state --jq .state 2>/dev/null)"; then
    printf '%s' "$answer"
  fi
}

# Use each run's own recorded spend. Continuation chain values include
# earlier batches, which have their own completed records.
_fi_af_report_cost_units() {
  local whole fraction
  whole="${1%%.*}"
  fraction=0000
  if [[ "$1" == *.* ]]; then fraction="${1#*.}0000"; fi
  printf '%d' "$((10#$whole * 10000 + 10#${fraction:0:4}))"
}

# shellcheck disable=SC2154  # AFI_* are populated by fi_af_item_read.
_fi_af_report_repo() {
  local state="$1" since="$2" now="$3" key="${1##*/}" file pr slug="" lookup="$4"
  local total=0 merged=0 opened=0 obsolete=0 baseline=0 other=0 cost=0 tokens=0
  local fixes=0 closed=0 pending=0
  local failed=0 cancelled=0 unlaunched=0
  local slug_pattern='^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$'
  local pr_pattern='^shipped: PR #([1-9][0-9]*)(,|$)'
  [[ -d "$state/done" && ! -L "$state" && ! -L "$state/done" ]] || return 1
  for file in "$state/done/"*; do
    [[ -f "$file" && ! -L "$file" ]] || continue
    fi_af_item_read "$file" || continue
    [[ "$AFI_id" == "${file##*/}" && "$AFI_slug" =~ $slug_pattern && "${AFI_slug//\//__}" == "$key" ]] || continue
    [[ "$AFI_finished" =~ ^[0-9]{1,12}$ && -n "$AFI_result" ]] || continue
    (( 10#$AFI_finished >= since && 10#$AFI_finished <= now )) || continue
    slug="$AFI_slug"

    total=$((total + 1))
    pr=""
    [[ "$AFI_result" != shipped:* ]] || pr="$AFI_pr"
    if [[ -z "$pr" && "$AFI_result" =~ $pr_pattern ]]; then pr="${BASH_REMATCH[1]}"; fi
    if [[ "$pr" =~ ^[1-9][0-9]*$ ]]; then
      case "$(_fi_af_report_state "$state" "$slug" "$pr" "$lookup")" in
        MERGED)
          merged=$((merged + 1))
          if [[ "$AFI_kind" == sweep ]]; then
            if [[ "$AFI_fixed" =~ ^[1-9][0-9]{0,5}$ ]]; then fixes=$((fixes + AFI_fixed)); fi
          else fixes=$((fixes + 1)); fi ;;
        CLOSED) closed=$((closed + 1)) ;;
        OPEN) pending=$((pending + 1)) ;;
        *) opened=$((opened + 1)) ;;
      esac
    else
      case "$AFI_result" in
        already-fixed:*|'stale: entry is no longer [open]'*|'stale: entry already has a fix reference'*|\
        'stale: fixed on '*" meanwhile")
          obsolete=$((obsolete + 1)) ;;
        'stale: tests fail at base'*|'stale: base tests timed out'*)
          baseline=$((baseline + 1)) ;;
        failed:*) failed=$((failed + 1)) ;;
        cancelled:*) cancelled=$((cancelled + 1)) ;;
        'stale: queued '*" and never launched"|'stale: ship retry never launched'*)
          unlaunched=$((unlaunched + 1)) ;;
        *) other=$((other + 1)) ;;
      esac
    fi
    if [[ "$AFI_cost" =~ ^[0-9]{1,10}(\.[0-9]{1,4})?$ ]]; then
      cost=$((cost + $(_fi_af_report_cost_units "$AFI_cost")))
    fi
    if [[ "$AFI_tokens" =~ ^[0-9]{1,12}$ ]]; then tokens=$((tokens + 10#$AFI_tokens)); fi
  done
  (( total )) || return 1
  printf '%s: %d completed, %d merged, %d unverified, %d obsolete, %d base test blocked, %d other\n' \
    "$slug" "$total" "$merged" "$opened" "$obsolete" "$baseline" "$other"
  printf '  %d fixes in merged PRs, %d open, %d closed without merge\n' "$fixes" "$pending" "$closed"
  printf '  %d failed, %d cancelled, %d never launched\n' "$failed" "$cancelled" "$unlaunched"
  printf '  Recorded usage: $%d.%04d and %d tokens\n' "$((cost / 10000))" "$((cost % 10000))" "$tokens"
  if (( baseline > 0 && baseline >= obsolete && baseline >= opened && baseline >= other )); then
    printf '  Next: run found-issues autofix ready in this repo and check its baseline test command.\n'
  elif (( opened > 0 && lookup == 0 )); then
    printf '  Next: add --check-prs to look up unverified PRs on GitHub.\n'
  elif (( failed + unlaunched + other > 0 )); then
    printf '  Next: run found-issues autofix status in this repo for recent run details.\n'
  fi
  return 0
}

fi_af_report() {
  local days=30 all=0 lookup=0 saw_result=0 now since state slug
  while (( $# )); do
    case "$1" in
      --all) all=1; shift ;;
      --check-prs) lookup=1; shift ;;
      --days)
        days="${2:-}"
        if [[ ! "$days" =~ ^[1-9][0-9]{0,3}$ ]] || (( days > 3650 )); then
          fi_err "autofix report: --days must be an integer from 1 to 3650"; return 2
        fi
        shift 2 ;;
      *) fi_unknown_arg "autofix report" "$1"; return 2 ;;
    esac
  done
  fi_af_root
  now="$(date +%s)" || return 1
  since=$((now - days * 86400))
  if (( all )); then
    for state in "$FI_AF_ROOT/"*; do
      if _fi_af_report_repo "$state" "$since" "$now" "$lookup"; then saw_result=1; fi
    done
  else
    slug="$(fi_repo_id 2>/dev/null)" || { fi_err "autofix report: not in a GitHub repo (use --all)"; return 1; }
    if _fi_af_report_repo "$FI_AF_ROOT/${slug//\//__}" "$since" "$now" "$lookup"; then saw_result=1; fi
  fi
  if (( saw_result )); then
    printf 'Last %d days of runs on this machine. ' "$days"
    if (( lookup )); then printf 'Checked PRs without local receipts on GitHub.\n'
    else printf 'Merged counts use local receipts only.\n'; fi
  else
    printf 'No completed auto-fix runs in the last %d days.\n' "$days"
  fi
}
