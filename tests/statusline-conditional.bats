#!/usr/bin/env bats

load 'helpers'

setup() {
  fi_setup_tmp
  export HOME="$TMP/home"
  mkdir -p "$HOME/.claude" "$TMP/bin"
  export PATH="$TMP/bin:$PATH"
  printf '%s\n' '#!/bin/bash' 'printf " | 2 issues"' > "$TMP/bin/found-issues"
  chmod +x "$TMP/bin/found-issues"
  sl="$HOME/.claude/statusline.sh"
  cat > "$sl" <<'HOST'
#!/bin/bash
set -eu
LINE1="repo"
if (( peers > 0 )); then
  if (( peers == 1 )); then
    LINE1="$LINE1 | peer"
  fi
fi
printf '%s\n' "${LINE1}"
HOST
  chmod +x "$sl"
  cp "$sl" original
}

teardown() { fi_teardown_tmp; }

check_counts() {
  run env peers=0 "$sl"
  [ "$status" -eq 0 ]
  [ "$output" = 'repo | 2 issues' ]
  run env peers=1 "$sl"
  [ "$status" -eq 0 ]
  [ "$output" = 'repo | peer | 2 issues' ]
}

@test "statusline: a nested optional last assignment never gates the count" {
  fi_run install-statusline
  [ "$status" -eq 0 ]
  check_counts
  fi_run uninstall-statusline
  [ "$status" -eq 0 ]
  cmp original "$sl"
}

@test "statusline: re-install moves a conditional block once and preserves the host" {
  fi_run install-statusline
  [ "$status" -eq 0 ]
  sed -n '/^# === found-issues plugin segment ===$/,/^# === end found-issues plugin segment ===$/p' "$sl" > block
  sed '/^    LINE1=/r block
' original > "$sl"
  mv "$sl" host
  ln -s "$PWD/host" "$sl"
  cp host before
  fi_run install-statusline
  [ "$status" -eq 0 ]
  [ -L "$sl" ]
  check_counts
  cmp before "$sl".fi-bak-*
  cp host repaired
  fi_run install-statusline
  [ "$status" -eq 0 ]
  cmp repaired host
  fi_run uninstall-statusline
  [ "$status" -eq 0 ]
  cmp original host
}

@test "statusline: default LINE1 integration does not report a custom splice gap" {
  printf '%s\n' 'LINE1="repo"' 'LINE1="$LINE1 ok"' 'echo "$LINE1"' > "$sl"
  fi_run install-statusline
  [ "$status" -eq 0 ]
  fi_run doctor-statusline-runtime
  [ "$status" -eq 0 ]
  [[ "$output" != *"splice gap"* ]]
}

@test "statusline: never moves past output or executes the host during installation" {
  sed '/^    LINE1=/a\
    echo "$LINE1" > ran
' original > "$sl"
  fi_run install-statusline
  [ "$status" -eq 0 ]
  [ ! -e ran ]
  run env peers=1 "$sl"
  [ "$status" -eq 0 ]
  [ "$(cat ran)" = 'repo | peer | 2 issues' ]
}

@test "statusline: commented assignments after output are ignored" {
  echo '# LINE1="$LINE1 commented"' >> "$sl"
  fi_run install-statusline
  [ "$status" -eq 0 ]
  check_counts
}

@test "statusline: optional LINE1 under nounset is safe on install and upgrade" {
  cat > "$sl" <<'HOST'
#!/bin/bash
set -eu
if (( peers )); then
  LINE1="repo"
  LINE1="$LINE1 | peer"
fi
echo "${LINE1:-no repo}"
HOST
  cp "$sl" original
  fi_run install-statusline
  [ "$status" -eq 0 ]
  run env peers=0 "$sl"
  [ "$status" -eq 0 ]
  [ "$output" = 'no repo' ]
  sed -n '/^# === found-issues plugin segment ===$/,/^# === end found-issues plugin segment ===$/p' "$sl" |
    sed '/&& LINE1=/c\
[[ -n "$__FI_SEG" ]] \&\& LINE1="$LINE1$__FI_SEG"
' > block
  sed '/^  LINE1=.*peer/r block
' original > "$sl"
  fi_run install-statusline
  [ "$status" -eq 0 ]
  run env peers=0 "$sl"
  [ "$status" -eq 0 ]
  [ "$output" = 'no repo' ]
  run env peers=1 "$sl"
  [ "$status" -eq 0 ]
  [ "$output" = 'repo | peer | 2 issues' ]
}

@test "statusline: keeps the block in a render function on install and re-install" {
  cat > "$sl" <<'HOST'
#!/bin/bash
set -eu
render() {
  local LINE1="repo"
  LINE1="$LINE1 branch"
  LINE1="$LINE1 ok"
  printf '%s\n' "$LINE1"
}
render
HOST
  fi_run install-statusline
  [ "$status" -eq 0 ]
  fi_run install-statusline
  [ "$status" -eq 0 ]
  run "$sl"
  [ "$status" -eq 0 ]
  [ "$output" = 'repo branch ok | 2 issues' ]
}

@test "statusline: a case arm keeps its original insertion point" {
  cat > "$sl" <<'HOST'
#!/bin/bash
LINE1=repo
case $1 in
  main)
    LINE1="$LINE1 | main"
    ;;
esac
printf '%s\n' "$LINE1"
HOST
  fi_run install-statusline
  [ "$status" -eq 0 ]
  cp "$sl" installed
  fi_run install-statusline
  [ "$status" -eq 0 ]
  cmp installed "$sl"
  run "$sl" main
  [ "$status" -eq 0 ]
  [ "$output" = 'repo | main | 2 issues' ]
}

@test "statusline: an invalid script never replaces the original" {
  echo 'if true; then' >> "$sl"
  cp "$sl" before
  fi_run install-statusline
  [ "$status" -ne 0 ]
  cmp before "$sl"
}
