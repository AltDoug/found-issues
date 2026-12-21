#!/usr/bin/env bash
# Trial only. Keep the production parser, remove per-field command substitutions.
set -o pipefail
export LC_ALL=C
unset CDPATH
root="$(cd "$(dirname "$0")/../.." && pwd)" || exit 1
# shellcheck source=../../lib/parse-entries.sh
source "$root/lib/parse-entries.sh" || exit 1

usage_error() {
  printf 'found-issues list: %s\n' "$1" >&2
  exit 2
}

[[ ${1:-} == list ]] || usage_error 'expected list --json'
shift
status=open cwd="" json=no
while (( $# )); do
  case $1 in
    --json) json=yes ;;
    --status=*) status=${1#*=} ;;
    --status)
      (( $# >= 2 )) || usage_error '--status requires a value (open|deferred|fixed|all)'
      status=$2; shift ;;
    --cwd=*) cwd=${1#*=} ;;
    --cwd)
      (( $# >= 2 )) || usage_error '--cwd requires a path'
      cwd=$2; shift ;;
    --path=*) : ;; # list --json deliberately ignores this text-only filter.
    --path)
      [[ -n ${2:-} ]] || usage_error '--path requires a path'
      shift ;;
    *) usage_error "unknown option: $1" ;;
  esac
  shift
done
[[ $json == yes ]] || usage_error 'expected list --json'
case "$status" in
  open|deferred|fixed|all) ;;
  *) usage_error "invalid --status: $status (use open|deferred|fixed|all)" ;;
esac
start="$(cd -P -- "${cwd:-${CLAUDE_PROJECT_DIR:-$PWD}}" 2>/dev/null && pwd -P)" || { echo '[]'; exit 0; }
file="$(fi_find_issues_file "$start")" || { echo '[]'; exit 0; }

# macOS awk truncates input at NUL. Protect the byte before reading lines,
# then replace embedded controls visibly so they cannot join pieces of a
# status or reference. Apply the same numbered filter as fi_entries.
numbered_entries() {
  tr '\000-\010\013\014\016-\037\177' '\001' <"$file" |
    awk -v sf="$status" '
      /^<<<<<<< / { conflict=1; next }
      /^>>>>>>> / { conflict=0; next }
      conflict || !/^- \[(open|deferred|fixed)\]/ { next }
      sf != "all" && index($0, "- [" sf "]") != 1 { next }
      {
        sub(/\r$/, "")
        gsub(/[\001\r]/, "\357\277\275")
        print NR ":" $0
      }'
}

# Unit separator has already been removed from the input. Prefix every row
# with its actual file line number and let one awk convert the whole batch.
records() {
  local numbered raw mute critical symptom prefix
  local no_location='^(- \[(open|fixed|deferred)\]( \[!\])? [0-9]{4}-[0-9]{2}-[0-9]{2}) — '
  local plain='^- \[(open|fixed|deferred)\]( \[!\])? ([0-9]{4}-[0-9]{2}-[0-9]{2}) ([^:[:space:]()]+)(:([0-9]+)(-([0-9]+))?)? — ([^(]*)$'
  local re_mute='\(mute-until: ([0-9]{4}-[0-9]{2}-[0-9]{2})\)'
  local re_fixed='\(fixed: ([0-9]{4}-[0-9]{2}-[0-9]{2})\)' re_verified='\(verified: (ai|review)\)'
  local re_renamed='\(renamed-from: ([^)]+)\)'
  local re_space='^- \[[a-z]+\]( \[!\])? [0-9]{4}-[0-9]{2}-[0-9]{2} (.+ .+):([0-9]+)(-([0-9]+))?(,[0-9]+(-[0-9]+)?)*$'
  local number=':[0-9]+(-[0-9]+)?(,[0-9]+(-[0-9]+)?)*'
  local pair="^(.+$number) [+] .+$number$"
  while IFS= read -r numbered || [[ -n "$numbered" ]]; do
    raw=${numbered#*:}
    # A canonical entry without annotations needs only the eight base fields
    # and raw text. Leave everything ambiguous to the full parser.
    if [[ $raw =~ $plain && ${BASH_REMATCH[4]} != '—' ]]; then
      critical=no
      [[ -n ${BASH_REMATCH[2]} ]] && critical=yes
      symptom=${BASH_REMATCH[9]}
      printf '%s\037' "${numbered%%:*}" "${BASH_REMATCH[1]}" "$critical" "${BASH_REMATCH[3]}" \
        "${BASH_REMATCH[4]}" "${BASH_REMATCH[6]}" "${BASH_REMATCH[8]}" \
        "${symptom%"${symptom##*[![:space:]]}"}"
      printf '%s\n' "$raw"
      continue
    fi
    if [[ $raw =~ $no_location ]]; then
      # Supply the empty location the legacy parser expects, keeping raw.
      prefix=${BASH_REMATCH[1]}
      fi_parse_entry_vars "$prefix ${raw#"$prefix"}" || return 1
    else
      fi_parse_entry_vars "$raw" || return 1
    fi
    # 3.16.1 discards the suffix of a path with spaces, even with a line number.
    prefix=${raw%% — *}
    if [[ $prefix =~ $pair ]]; then prefix=${BASH_REMATCH[1]}; fi
    if [[ $prefix != *": "* && $prefix =~ $re_space ]]; then
      FE_path=${BASH_REMATCH[2]}
      FE_line=${BASH_REMATCH[3]}
      FE_line_end=${BASH_REMATCH[5]}
    fi
    # The original parser searches the whole symptom for these four tags.
    # In particular, documentation about verification is not verification.
    mute="" FE_verified="" FE_fixed_date="" FE_renamed_from=""
    [[ $FI_ANN_TAIL =~ $re_mute ]] && mute=${BASH_REMATCH[1]}
    [[ $FI_ANN_TAIL =~ $re_verified ]] && FE_verified=${BASH_REMATCH[1]}
    [[ $FI_ANN_TAIL =~ $re_fixed ]] && FE_fixed_date=${BASH_REMATCH[1]}
    [[ $FI_ANN_TAIL =~ $re_renamed ]] && FE_renamed_from=${BASH_REMATCH[1]}
    printf '%s\037' "${numbered%%:*}" "$FE_status" "$FE_critical" "$FE_date" \
      "$FE_path" "$FE_line" "$FE_line_end" "$FE_symptom" "$FE_fix" \
      "$FE_prs" "$FE_prs_auto" "$FE_prs_closed" "$FE_commits" "$FE_commits_auto" \
      "$FE_commits_stale" "$FE_verified" "$FE_fixed_date" "$FE_renamed_from" \
      "$mute" "$FE_fixtag" "$FE_decide" "$FE_decided" "$FE_manual" "$FE_until" \
      "$FE_autofix_failed" "$FE_hold"
    printf '%s\n' "$raw"
  done
}

json_array() {
  awk -F '\037' '
    function value(i, s,   prefix, c) {
      if (i == 3) return s == "yes" ? "true" : "false"
      if (s == "") return "null"
      if (i == 1 || i == 6 || i == 7) {
        sub(/^0+/, "", s)
        return s == "" ? "0" : s
      }
      # BSD awk and mawk disagree on backslashes in gsub replacement strings.
      while (match(s, /[\\"\t]/)) {
        c = substr(s, RSTART, 1)
        prefix = prefix substr(s, 1, RSTART - 1) "\\" (c == "\t" ? "t" : c)
        s = substr(s, RSTART + 1)
      }
      return "\"" prefix s "\""
    }
    BEGIN {
      n = split("line_no status critical date path line line_end symptom suggested prs prs_auto prs_closed commits commits_auto commits_stale verified fixed_date renamed_from mute_until fix_tag decide decided manual until autofix_failed hold raw", keys, " ")
      printf "["
    }
    {
      if (NF == 9) { $n = $9; $9 = "" }
      if (NF != n) exit 1
      printf "%s{", (NR == 1 ? "" : ",")
      for (i = 1; i <= n; ++i) printf "%s\"%s\":%s", (i == 1 ? "" : ","), keys[i], value(i, $i)
      printf "}"
    }
    END { print "]" }'
}

# Buffer before printing so a read or conversion failure cannot return a prefix.
result="$(numbered_entries | records | json_array)" || exit 1
printf '%s\n' "$result"
