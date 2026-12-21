#!/usr/bin/env bash
# autofix-config.sh — v3 auto-fix settings, kill switch, state paths, test
# command and engine (spec 2026-10-03 §5 step 3, §7, §8, §9).
#
# Sourced by bin/found-issues. Defines functions only.
# Compatible with bash 3.2+ (macOS system bash).
#
# Functions:
#   fi_af_cfg <key> <default>
#   fi_af_int <key> <default>
#   fi_af_cap_int <key>
#   fi_af_budget
#   fi_af_codex_margs <fixer|verifier|classifier>
#   fi_af_root
#   fi_af_enabled
#   fi_af_dirs <owner/repo>
#   fi_af_context
#   fi_af_test_command <dir>
#   fi_af_sweep_test_command <dir>
#   fi_af_fixer_test_command <dir>
#   fi_af_engine [<explicit>] / fi_af_engine_setting / fi_af_item_engine
#   fi_af_no_prompts
#   fi_cfg_show_line <key>
#   cmd_config [<key> [<value>|--unset]] [--global]

FI_AF_ROOT="" FI_AF_WHY="" FI_AF_ST="" FI_AF_RUNS="" FI_AF_SLUG=""

# git config reads global then local, so a per-repo value overrides.
fi_af_cfg() {
  local v
  v="$(git config --get "found-issues.autofix.$1" 2>/dev/null || true)"
  printf '%s' "${v:-$2}"
}

fi_af_int() {
  local v
  v="$(fi_af_cfg "$1" "$2")"
  if [[ ! "$v" =~ ^[0-9]+$ ]] || (( 10#$v < 1 )); then
    fi_err "found-issues: found-issues.autofix.$1=$v is not a positive integer — using $2"
    v="$2"
  fi
  printf '%s' "$((10#$v))"
}

# 3.3.0 spec section 9: fixes per sweep PR. sweepMax (<= 3.2.x: entries per
# sweep) still sets it when sweepBatch is unset.
fi_af_sweep_batch() {
  if [[ -n "$(fi_af_cfg sweepBatch "")" ]]; then fi_af_int sweepBatch 8
  elif [[ -n "$(fi_af_cfg sweepMax "")" ]]; then fi_af_int sweepMax 8
  else printf '8'; fi
}

# 3.3.0: an opt-in cap. Unset prints nothing (no cap); a value that is not a
# positive integer warns and also means no cap.
fi_af_cap_int() {
  local v
  v="$(fi_af_cfg "$1" "")"
  [[ -n "$v" ]] || return 0
  if [[ ! "$v" =~ ^[0-9]+$ ]] || (( 10#$v < 1 )); then
    fi_err "found-issues: found-issues.autofix.$1=$v is not a positive integer — no cap"
    return 0
  fi
  printf '%s' "$((10#$v))"
}

# Dollar cap for this run, or nothing: opt-in since 3.3.0 (spec §8). A
# sweep has its own key, which covers every batch of the sweep.
fi_af_budget() {
  local v key=runBudget
  [[ "${AFI_kind:-}" == "sweep" ]] && key=sweepBudget
  v="$(fi_af_cfg "$key" "")"
  [[ -n "$v" ]] || return 0
  if [[ ! "$v" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
    fi_err "found-issues: found-issues.autofix.$key=$v is not a USD amount — no dollar cap"
    return 0
  fi
  printf '%s' "$v"
}

# 3.3.0 spec section 1: the -m/effort pair for one Codex role. Effort is fixed
# per role in code, as the claude engine's is. inherit (any case) leaves both
# out, so the user's ~/.codex/config.toml decides. A value that is empty after
# trimming or starts with '-' (a raw `git config` typo such as "--unset" would
# reach codex as a flag) is ignored: the role default is used and
# FI_AF_MWARN says so. Sets FI_AF_MARGS, FI_AF_MDESC and FI_AF_MWARN.
FI_AF_MARGS=() FI_AF_MDESC="" FI_AF_MWARN=""
fi_af_codex_margs() {
  local key=codexModel def=gpt-6.1-sol effort=medium role="$1" m lc
  case "$1" in
    classifier) effort=low ;;
    verifier) key=codexVerifierModel def=gpt-6-astra effort=high ;;
  esac
  m="$(fi_af_cfg "$key" "$def")"
  m="${m#"${m%%[![:space:]]*}"}"
  m="${m%"${m##*[![:space:]]}"}"
  FI_AF_MARGS=() FI_AF_MWARN=""
  if [[ -z "$m" || "$m" == -* ]]; then
    FI_AF_MWARN="invalid codex model '$(fi_af_cfg "$key" "$def")' for $role; using default $def"
    m="$def"
  fi
  lc="$(printf '%s' "$m" | tr '[:upper:]' '[:lower:]')"
  if [[ "$lc" == inherit ]]; then FI_AF_MDESC=inherit; return 0; fi
  FI_AF_MARGS=(-m "$m" -c "model_reasoning_effort=$effort")
  FI_AF_MDESC="$m ($effort)"
}

fi_af_root() {
  FI_AF_ROOT="${FOUND_ISSUES_STATE_DIR:-$HOME/.claude/found-issues}/autofix"
}

# On: the toggle is true here, nothing switched it off, and origin is on
# GitHub (v3.0.0 is GitHub-PR-mode only, spec §2).
fi_af_enabled() {
  FI_AF_WHY=""
  case "${FOUND_ISSUES_AUTOFIX:-}" in
    off|0|false|no) FI_AF_WHY="FOUND_ISSUES_AUTOFIX=off"; return 1 ;;
  esac
  fi_af_root
  if [[ -e "$FI_AF_ROOT/disabled" ]]; then
    FI_AF_WHY="switched off (found-issues autofix on)"; return 1
  fi
  # fi_af_repo_cfg / fi_af_origin_ok (autofix-queue.sh) are shared with the
  # Stop-hook fallback (fi_afh_stop), so the two gates cannot drift.
  fi_af_repo_cfg .
  [[ "$FI_AF_RC_ON" == "true" ]] || { FI_AF_WHY="found-issues.autofix is not true"; return 1; }
  fi_af_origin_ok . || { FI_AF_WHY="origin is not a GitHub repo"; return 1; }
}

fi_af_dirs() {
  local key="${1//\//__}"
  fi_af_root
  FI_AF_ST="$FI_AF_ROOT/$key"
  FI_AF_RUNS="${FOUND_ISSUES_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/found-issues}/autofix/$key/runs"
  mkdir -p "$FI_AF_ST/queue" "$FI_AF_ST/running" "$FI_AF_ST/done" "$FI_AF_ST/day" "$FI_AF_RUNS"
}

fi_af_context() {
  FI_AF_SLUG="$(fi_repo_id 2>/dev/null)" || { fi_err "autofix: not in a GitHub repo"; return 1; }
  fi_af_dirs "$FI_AF_SLUG"
}

# _fi_af_has <file> <literal> — 0 if any line contains the literal.
_fi_af_has() {
  local line
  [[ -f "$1" ]] || return 1
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ "$line" == *"$2"* ]] && return 0
  done <"$1"
  return 1
}

# npm's generated placeholder ("no test specified") is not a test command.
_fi_af_npm_test() {
  local line re='"test"[[:space:]]*:[[:space:]]*"(([^"\\]|\\.)*)"'
  [[ -f "$1" ]] || return 1
  while IFS= read -r line || [[ -n "$line" ]]; do
    if [[ "$line" =~ $re ]]; then
      [[ "${BASH_REMATCH[1]}" != *"no test specified"* ]]
      return
    fi
  done <"$1"
  return 1
}

_fi_af_make_test() {
  local line
  [[ -f "$1" ]] || return 1
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ "$line" == test:* ]] && return 0
  done <"$1"
  return 1
}

# A fresh fix worktree has no node_modules: install with the lockfile's tool.
# With no lockfile, write none (it would ship as part of the fix).
_fi_af_node_cmd() {
  if [[ -f "$1/pnpm-lock.yaml" ]]; then printf 'pnpm install --frozen-lockfile && pnpm test'
  elif [[ -f "$1/bun.lock" || -f "$1/bun.lockb" ]]; then printf 'bun install --frozen-lockfile && bun run test'
  elif [[ -f "$1/yarn.lock" ]]; then printf 'yarn install --frozen-lockfile && yarn test'
  elif [[ -f "$1/package-lock.json" ]]; then printf 'npm ci && npm test'
  else printf 'npm install --no-package-lock && npm test'
  fi
}

_fi_af_pytest() {
  local f
  [[ -f "$1/pytest.ini" || -f "$1/conftest.py" ]] && return 0
  _fi_af_has "$1/pyproject.toml" '[tool.pytest' && return 0
  _fi_af_has "$1/setup.cfg" '[tool:pytest]' && return 0
  [[ -f "$1/pyproject.toml" ]] || return 1
  for f in "$1"/tests/test_*.py; do [[ -f "$f" ]] && return 0; done
  return 1
}

# Spec §5 step 3: the setting, else every suite whose marker matches, joined
# with && (3.6.0: the first match alone skipped kh2-midgar's pytest suite).
# make test, often a wrapper around the rest, only when nothing else matches.
fi_af_test_command() {
  local d="$1" cmd f out=""
  shift
  cmd="$(git -C "$d" config "$@" --get found-issues.autofix.testCommand 2>/dev/null || true)"
  if [[ -n "$cmd" ]]; then printf '%s' "$cmd"; return 0; fi
  for f in "$d"/tests/*.bats; do
    [[ -f "$f" ]] && { out="bats tests/"; break; }
  done
  _fi_af_npm_test "$d/package.json" && out="${out:+$out && }$(_fi_af_node_cmd "$d")"
  if _fi_af_pytest "$d"; then
    if [[ -f "$d/uv.lock" ]]; then out="${out:+$out && }uv run --frozen pytest -q"; else out="${out:+$out && }pytest"; fi
  fi
  [[ -f "$d/go.mod" ]] && out="${out:+$out && }go test ./..."
  [[ -f "$d/Cargo.toml" ]] && out="${out:+$out && }cargo test"
  if [[ -f "$d/gradlew" ]]; then out="${out:+$out && }./gradlew test --no-daemon -q"
  elif [[ -f "$d/build.gradle" || -f "$d/build.gradle.kts" ]]; then out="${out:+$out && }gradle test -q"
  fi
  if [[ -f "$d/mvnw" ]]; then out="${out:+$out && }./mvnw -q test"
  elif [[ -f "$d/pom.xml" ]]; then out="${out:+$out && }mvn -q test"
  fi
  [[ -n "$out" ]] || { _fi_af_make_test "$d/Makefile" && out="make test"; }
  [[ -n "$out" ]] || return 1
  printf '%s' "$out"
}

# 3.14.0: the command the headless fixer itself may run, when it is not the
# test command (found-issues.autofix.fixerTestCommand; rc 1 when unset). For
# a repo whose test command cannot work in the fixer's sandbox: one that
# sends the suite to another machine over ssh found no key there and ran the
# whole suite on the spot (agent-config, 2026-12-20). Bash still proves every
# fix with the test command, outside the sandbox.
fi_af_fixer_test_command() {
  local dir="$1" cmd
  shift
  cmd="$(git -C "$dir" config "$@" --get found-issues.autofix.fixerTestCommand 2>/dev/null || true)"
  [[ -n "$cmd" ]] || return 1
  printf '%s' "$cmd"
}

# An explicit git setting. Do not follow includes that can point into the
# checkout and let a tracked file opt in to focused sweep tests.
fi_af_sweep_test_command() {
  local cmd
  cmd="$(git -C "$1" config --no-includes --get found-issues.autofix.sweepTestCommand 2>/dev/null)" || return 1
  [[ "$cmd" == *[![:space:]]* ]] || return 1
  printf '%s' "$cmd"
}

# Spec §9: engine=auto follows the calling harness. Phase 3's hook passes
# the harness explicitly; this fallback serves launcher B and a hand-run
# `autofix run` (queueing records the setting: fi_af_engine_setting).
fi_af_engine() {
  local e="${1:-}"
  [[ -n "$e" ]] || e="$(fi_af_cfg engine auto)"
  case "$e" in
    claude|codex|agy) printf '%s' "$e"; return 0 ;;
    auto) ;;
    *) fi_err "found-issues: found-issues.autofix.engine=$e (want auto, claude, codex or agy) — using auto" ;;
  esac
  case "${FOUND_ISSUES_HARNESS:-}" in claude|codex|agy) printf '%s' "$FOUND_ISSUES_HARNESS"; return 0 ;; esac
  if [[ "${AGENT_HARNESS:-}" == antigravity || -n "${ANTIGRAVITY_CONVERSATION_ID:-}" ]]; then
    printf agy; return 0
  fi
  if [[ -n "${CLAUDECODE:-}" ]]; then printf 'claude'; return 0; fi
  if [[ -n "$(compgen -v CODEX_ 2>/dev/null || true)" ]]; then printf 'codex'; return 0; fi
  command -v claude >/dev/null 2>&1 && { printf 'claude'; return 0; }
  command -v codex >/dev/null 2>&1 && { printf 'codex'; return 0; }
  return 1
}

# The engine an item records when it is queued: an explicit engine
# setting, else auto, which the harness that launches it resolves (ledger
# lib/autofix-hook.sh:124: resolving at queue time pinned an item logged in
# Claude Code to claude even when a Codex Stop hook drained it).
fi_af_engine_setting() {
  local e
  e="$(fi_af_cfg engine auto)"
  case "$e" in
    claude|codex|agy) printf '%s' "$e" ;;
    auto) printf 'auto' ;;
    *) fi_err "found-issues: found-issues.autofix.engine=$e (want auto, claude, codex or agy) — using auto"; printf 'auto' ;;
  esac
}

# The engine a loaded item (AFI_*) runs on when its launcher names none: an
# explicit engine recorded at queue time (or a continuation's chain
# engine); for an item queued as auto, what fi_af_engine detects here
# (launcher B only runs inside Claude Code). A resolved engine an earlier run
# wrote back never pins an auto item to that harness.
fi_af_item_engine() {
  if [[ "${AFI_engine_q:-}" != auto ]]; then
    case "${AFI_engine:-}" in claude|codex|agy) printf '%s' "$AFI_engine"; return 0 ;; esac
  fi
  fi_af_engine auto
}

# Spec §1: nothing auto-fix launches may prompt. Unattended git/gh must
# fail instead of waiting on a credential prompt (git asks on /dev/tty even
# with stdin redirected). A user's own GIT_SSH_COMMAND is kept.
fi_af_no_prompts() {
  export GIT_TERMINAL_PROMPT=0 GH_PROMPT_DISABLED=1
  [[ -n "${GIT_SSH_COMMAND:-}" ]] || export GIT_SSH_COMMAND="ssh -o BatchMode=yes"
}

# Spec §8 settings: key|kind|default ("" = detected or none).
_FI_CFG_KEYS='autofix|bool|false
autofix.engine|engine|auto
autofix.agyModel|gemini|gemini-4-neon-medium
autofix.agyVerifierModel|gemini|gemini-4-carbon-high
autofix.agyRunTokens|int|
autofix.agySweepTokens|int|
autofix.codexModel|model|gpt-6.1-sol
autofix.codexVerifierModel|model|gpt-6-astra
autofix.testCommand|text|
autofix.sweepTestCommand|text|
autofix.fixerTestCommand|text|
autofix.worktreeFiles|text|
autofix.dailyFixes|int|5
autofix.dailySweeps|int|1
autofix.sweepThreshold|int|5
autofix.sweepBatch|int|8
autofix.runBudget|usd|
autofix.sweepBudget|usd|
autofix.codexRunTokens|int|
autofix.codexSweepTokens|int|
autofix.runTimeoutMin|int|20
autofix.testSlot|bool|true
autofix.niceness|niceness|10'

FI_CFG_KEY="" FI_CFG_KIND="" FI_CFG_DEF="" FI_CFG_VAL="" FI_CFG_SRC=""

# Canonical key for a name given with or without the found-issues. prefix,
# in any case (git config names are case-insensitive). rc 1 = unknown.
_fi_cfg_spec() {
  local want line k
  want="$(printf '%s' "${1#found-issues.}" | tr '[:upper:]' '[:lower:]')"
  while IFS= read -r line; do
    k="${line%%|*}"
    if [[ "$(printf '%s' "$k" | tr '[:upper:]' '[:lower:]')" == "$want" ]]; then
      FI_CFG_KEY="$k"; line="${line#*|}"; FI_CFG_KIND="${line%%|*}"; FI_CFG_DEF="${line#*|}"
      return 0
    fi
  done <<<"$_FI_CFG_KEYS"
  return 1
}

# Normalizes FI_CFG_VAL for the key's kind; rc 1 with a reason on stderr.
_fi_cfg_valid() {
  case "$FI_CFG_KIND" in
    bool)
      case "$FI_CFG_VAL" in
        true|on|yes|1) FI_CFG_VAL=true ;;
        false|off|no|0) FI_CFG_VAL=false ;;
        *) fi_err "config: found-issues.$FI_CFG_KEY takes true or false"; return 1 ;;
      esac ;;
    engine)
      [[ "$FI_CFG_VAL" =~ ^(auto|claude|codex|agy)$ ]] \
        || { fi_err "config: found-issues.$FI_CFG_KEY takes auto, claude, codex or agy"; return 1; } ;;
    int)
      if [[ ! "$FI_CFG_VAL" =~ ^[0-9]+$ ]] || (( 10#$FI_CFG_VAL < 1 )); then
        fi_err "config: found-issues.$FI_CFG_KEY takes a whole number of 1 or more"; return 1
      fi ;;
    niceness)
      [[ "$FI_CFG_VAL" =~ ^([0-9]|1[0-9])$ ]] \
        || { fi_err "config: found-issues.$FI_CFG_KEY takes 0 (off) to 19"; return 1; } ;;
    usd)
      if [[ ! "$FI_CFG_VAL" =~ ^[0-9]+(\.[0-9]+)?$ || "$FI_CFG_VAL" =~ ^0+(\.0+)?$ ]]; then
        fi_err "config: found-issues.$FI_CFG_KEY takes a USD amount above 0, e.g. 3 or 2.5"; return 1
      fi ;;
    gemini)
      [[ "$FI_CFG_VAL" =~ ^gemini-[A-Za-z0-9._-]+$ ]] \
        || { fi_err "config: found-issues.$FI_CFG_KEY takes a Gemini id from agy models"; return 1; } ;;
    model)
      [[ "$(printf '%s' "$FI_CFG_VAL" | tr '[:upper:]' '[:lower:]')" == inherit ]] && FI_CFG_VAL=inherit
      [[ "$FI_CFG_VAL" =~ ^[A-Za-z0-9._:/-]+$ && "$FI_CFG_VAL" != -* ]] \
        || { fi_err "config: found-issues.$FI_CFG_KEY takes a Codex model name (e.g. gpt-6.1-sol) or inherit"; return 1; } ;;
    text)
      [[ -n "$FI_CFG_VAL" ]] || { fi_err "config: found-issues.$FI_CFG_KEY needs a value"; return 1; } ;;
  esac
}

# Effective value and where it comes from (local, global, default,
# detected or none) for one key; sets FI_CFG_VAL and FI_CFG_SRC.
fi_cfg_show_line() {
  local out root
  local includes=--includes
  _fi_cfg_spec "$1" || return 1
  [[ "$FI_CFG_KEY" != autofix.sweepTestCommand ]] || includes=--no-includes
  out="$(git config "$includes" --show-scope --get "found-issues.$FI_CFG_KEY" 2>/dev/null || true)"
  if [[ -n "$out" ]]; then
    FI_CFG_SRC="${out%%$'\t'*}" FI_CFG_VAL="${out#*$'\t'}"
    return 0
  fi
  FI_CFG_VAL="$FI_CFG_DEF" FI_CFG_SRC=default
  if [[ "$FI_CFG_KEY" == autofix.testCommand ]]; then
    root="$(git rev-parse --show-toplevel 2>/dev/null || true)"
    if [[ -n "$root" ]] && FI_CFG_VAL="$(fi_af_test_command "$root")"; then
      FI_CFG_SRC=detected
    else
      FI_CFG_VAL="(none detected)" FI_CFG_SRC=none
    fi
  fi
}

# 3.3.0: only a legacy sweepMax is set, so the sweepBatch row shows the batch
# size the sweep really uses and where it came from (git config scope).
_fi_cfg_legacy_batch() {
  local out
  [[ "$FI_CFG_KEY" == autofix.sweepBatch && "$FI_CFG_SRC" == default ]] || return 0
  out="$(git config --show-scope --get found-issues.autofix.sweepMax 2>/dev/null || true)"
  [[ -n "$out" ]] || return 0
  FI_CFG_SRC="${out%%$'\t'*}" FI_CFG_VAL="$(fi_af_sweep_batch 2>/dev/null || printf 8) (from legacy sweepMax)"
}

# autofix.sweepMax was replaced by autofix.sweepBatch (3.3.0). It is no longer
# a setting (setting it is refused, naming the new key) but --unset still
# removes a value an older version left behind, here or with --global.
_fi_cfg_legacy_sweepmax() {
  local scope="$1" unset_it="$2" val="$3"
  if (( unset_it )); then
    if [[ "$scope" == --local ]]; then
      git rev-parse --git-dir >/dev/null 2>&1 \
        || { fi_err "config: not in a git repo — use --global to unset it for every repo"; return 1; }
    fi
    git config "$scope" --unset found-issues.autofix.sweepMax 2>/dev/null || true
    printf 'Unset found-issues.autofix.sweepMax (%s)\n' "${scope#--}"
    return 0
  fi
  fi_err "config: autofix.sweepMax is replaced by autofix.sweepBatch (fixes per sweep PR): set that instead; autofix.sweepMax --unset still removes an old value"
  return 2
}

# Phase 5 ruling 7: list, get, set (this repo, or --global), --unset.
cmd_config() {
  local key="" val="" unset_it=0 scope=--local line
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --global) scope=--global; shift ;;
      --unset) unset_it=1; shift ;;
      -h|--help)
        printf 'Usage: found-issues config                          List the auto-fix settings\n'
        printf '       found-issues config <key>                    Print one value\n'
        printf '       found-issues config <key> <value> [--global] Set it (this repo, or every repo)\n'
        printf '       found-issues config <key> --unset [--global] Remove it\n'
        return 0 ;;
      -*) fi_unknown_arg config "$1"; return 2 ;;
      *)
        if [[ -z "$key" ]]; then key="$1"
        elif [[ -z "$val" ]]; then val="$1"
        else fi_unknown_arg config "$1"; return 2; fi
        shift ;;
    esac
  done
  if [[ -z "$key" ]]; then
    while IFS= read -r line; do
      fi_cfg_show_line "${line%%|*}"
      _fi_cfg_legacy_batch
      printf 'found-issues.%-24s %s  (%s)\n' "$FI_CFG_KEY" "$FI_CFG_VAL" "$FI_CFG_SRC"
    done <<<"$_FI_CFG_KEYS"
    return 0
  fi
  if [[ "$(printf '%s' "${key#found-issues.}" | tr '[:upper:]' '[:lower:]')" == autofix.sweepmax ]]; then
    _fi_cfg_legacy_sweepmax "$scope" "$unset_it" "$val"; return
  fi
  _fi_cfg_spec "$key" || { fi_err "config: unknown setting $key (run: found-issues config)"; return 2; }
  if [[ "$scope" == --local ]] && { (( unset_it )) || [[ -n "$val" ]]; }; then
    git rev-parse --git-dir >/dev/null 2>&1 \
      || { fi_err "config: not in a git repo — use --global to set it for every repo"; return 1; }
  fi
  if (( unset_it )); then
    git config "$scope" --unset "found-issues.$FI_CFG_KEY" 2>/dev/null || true
    printf 'Unset found-issues.%s (%s)\n' "$FI_CFG_KEY" "${scope#--}"
    return 0
  fi
  if [[ -z "$val" ]]; then
    fi_cfg_show_line "$FI_CFG_KEY"; printf '%s\n' "$FI_CFG_VAL"; return 0
  fi
  FI_CFG_VAL="$val"
  _fi_cfg_valid || return 2
  git config "$scope" "found-issues.$FI_CFG_KEY" "$FI_CFG_VAL" || return 1
  printf 'Set found-issues.%s = %s (%s)\n' "$FI_CFG_KEY" "$FI_CFG_VAL" "${scope#--}"
  # Switched off here (or everywhere): its STUCK marker would outlive the switch.
  if [[ "$FI_CFG_KEY" == autofix && "$FI_CFG_VAL" == false ]]; then
    if [[ "$scope" == --global ]]; then fi_af_stuck_clear --global
    else fi_af_stuck_clear "$(git rev-parse --show-toplevel 2>/dev/null || true)"; fi
  fi
  if [[ "$scope" == --global ]]; then
    local local_val
    local_val="$(git config --local --get "found-issues.$FI_CFG_KEY" 2>/dev/null || true)"
    [[ -z "$local_val" ]] || printf 'Note: this repo has its own value (%s), which overrides the global one here. Remove it with: found-issues config %s --unset\n' "$local_val" "$FI_CFG_KEY"
  fi
  if [[ "$FI_CFG_KEY" == autofix && "$FI_CFG_VAL" == true ]]; then
    printf 'Fix PRs merge themselves once their checks pass, and runs bill your Claude or Codex account, including in the background.\n'
    printf 'Stop it any time: found-issues autofix off (every repo) or found-issues config autofix false.\n'
  fi
}
