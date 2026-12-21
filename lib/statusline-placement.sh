#!/usr/bin/env bash
# The default Bash host may append optional LINE1 fields inside a branch.
# Ask Bash where a complete command ends. Never execute the host to find it.
fi_sl_complete() {
  local diagnostics suffix
  # A complete statement inside a render function is also safe. Try
  # closing just its brace, never an open if, loop or command substitution.
  for suffix in '' '}'; do
    # An unfinished here-document can warn and still exit zero.
    if diagnostics="$({ head -n "$2" "$1" && printf '\n%s\n' "$suffix"; } |
        BASH_ENV= bash --noprofile --norc -n 2>&1)" && [[ -z "$diagnostics" ]]; then
      return 0
    fi
  done
  return 1
}

# Move across adjacent closing fi lines only. Never skip a print, a
# command that consumes LINE1, or a function boundary.
fi_sl_boundary() {
  local file="$1" after="$2" candidate
  if fi_sl_complete "$file" "$after"; then
    printf '%s\n' "$after"
    return 0
  fi
  while IFS= read -r candidate || [[ -n "$candidate" ]]; do
    if fi_sl_complete "$file" "$candidate"; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done < <(awk -v n="$after" '
    NR <= n {next}
    /^[[:space:]]*(#|$)/ {next}
    /^[[:space:]]*fi[[:space:]]*(#.*)?$/ {print NR; if (++tries == 16) exit; next}
    {exit}
  ' "$file")
  # Keep the existing insertion point for other layouts (case arms,
  # loops, early prints). The installer checks the whole result with -n.
  printf '%s\n' "$after"
}

# Repair a v3.16.0 or earlier inline block without uninstalling it first.
# Keep the block itself, including any user additions, and the symlink.
fi_sl_repair_inline() {
  local file start end after tmp mode backup
  file="$(fi_resolve_link "$FI_STATUSLINE_FILE")" || return 1
  start="$(grep -nxF "$FI_STATUSLINE_START_MARKER" "$file" | cut -d: -f1)" || return 1
  end="$(grep -nxF "$FI_STATUSLINE_END_MARKER" "$file" | cut -d: -f1)" || return 1
  if [[ ! "$start" =~ ^[0-9]+$ || ! "$end" =~ ^[0-9]+$ ]] ||
     [[ "$(sed -n "$((start+1))p" "$file")" != '# Inline-appended to LINE1 by `found-issues install-statusline`.' ]] ||
     fi_sl_complete "$file" "$end"; then
    printf 'install-statusline: already installed (and current) in %s\n' "$FI_STATUSLINE_FILE"
    return 0
  fi
  after="$(fi_sl_boundary "$file" "$end")" || return 1
  if [[ "$after" == "$end" ]]; then
    printf 'install-statusline: already installed in %s (kept existing placement)\n' "$FI_STATUSLINE_FILE"
    return 0
  fi
  mode="$(fi_capture_mode "$file")"
  tmp="$(mktemp "$(dirname "$file")/.found-issues-statusline.XXXXXX")" || return 1
  # Before moving the old append, guard against LINE1 itself being
  # optional in a host using set -u. Only change our exact generated line.
  if ! awk -v a="$start" -v b="$end" -v n="$after" \
      -v legacy='[[ -n "$__FI_SEG" ]] && LINE1="$LINE1$__FI_SEG"' '
    NR>=a && NR<=b {
      if ($0 == legacy) block=block "[[ -n \"${LINE1+x}\" ]] && "
      block=block $0 ORS
      next
    }
    {print}
    NR==n {printf "%s", block; moved=1}
    END {if (!moved) exit 1}
  ' "$file" > "$tmp" || ! BASH_ENV= bash --noprofile --norc -n "$tmp" ||
     ! chmod "$mode" "$tmp" || ! backup="$(fi_save_statusline_backup "$FI_STATUSLINE_FILE")" ||
     ! mv "$tmp" "$file"; then
    rm -f "$tmp"
    fi_err "install-statusline: could not safely move the inline block"
    return 1
  fi
  printf 'install-statusline: moved the inline segment outside the conditional. Backup: %s\n' "$backup"
}
