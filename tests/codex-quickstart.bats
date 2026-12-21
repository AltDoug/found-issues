#!/usr/bin/env bats
# Exercise the public install block with no network, real profile or model.
bats_require_minimum_version 1.5.0

fi_install_block() {
  awk '/^### Codex$|^## Installing for Codex$/ {section=1}
       section && /^```bash$/ {block=1; next}
       block && /^```$/ {exit}
       block {print}' "$1"
}

setup() {
  local root
  root="$(cd "$BATS_TEST_DIRNAME/.." && pwd)"
  export HOME="$BATS_TEST_TMPDIR/home" CODEX_HOME="$BATS_TEST_TMPDIR/alternate profile"
  export FI_ROOT="$BATS_TEST_TMPDIR/plugin with spaces"
  mkdir -p "$HOME/bin" "$FI_ROOT/bin"
  export PATH="$HOME/bin:$PATH"
  cat > "$HOME/bin/codex" <<'STUB'
#!/usr/bin/env bash
echo "$*" >> "$HOME/calls"
case "$*" in
  'plugin marketplace add AltDoug/claude-plugins') exit 0 ;;
  'plugin add found-issues@altdoug-plugins --json')
    printf '%s\n' "$INSTALL_RESULT"
    exit "${INSTALL_RC:-0}" ;;
  *) exit 42 ;;
esac
STUB
  cat > "$FI_ROOT/bin/found-issues" <<'STUB'
#!/usr/bin/env bash
[ "$#" = 3 ] && [ "$1" = install-codex-hooks ] && [ "$2" = --codex-home ] &&
  printf '%s\n' "$3" > "$HOME/target"
STUB
  chmod +x "$HOME/bin/codex" "$FI_ROOT/bin/found-issues"
  export INSTALL_RESULT
  INSTALL_RESULT="$(jq -nc --arg path "$FI_ROOT" '{pluginId:"found-issues@altdoug-plugins",installedPath:$path}')"
  fi_install_block "$root/README.md" > "$HOME/install.bash"
  [ -s "$HOME/install.bash" ]
  [ "$(cat "$HOME/install.bash")" = "$(fi_install_block "$root/AGENTS.md")" ]
}

@test "Codex quick start uses the returned binary and the active profile" {
  run bash "$HOME/install.bash"
  [ "$status" -eq 0 ]
  [ "$(cat "$HOME/target")" = "$CODEX_HOME" ]
  [ "$(head -1 "$HOME/calls")" = "plugin marketplace add AltDoug/claude-plugins" ]
  unset CODEX_HOME
  run bash "$HOME/install.bash"
  [ "$status" -eq 0 ]
  [ "$(cat "$HOME/target")" = "$HOME/.codex" ]
}

@test "Codex quick start stops on missing jq, failed install or unrelated output" {
  printf '#!/usr/bin/env bash\nexit 127\n' > "$HOME/bin/jq"
  chmod +x "$HOME/bin/jq"
  run -127 bash "$HOME/install.bash"
  [ ! -e "$HOME/calls" ]
  rm "$HOME/bin/jq"
  run env INSTALL_RC=1 bash "$HOME/install.bash"
  [ "$status" -ne 0 ]
  [ ! -e "$HOME/target" ]
  local result
  for result in "" '{}' "${INSTALL_RESULT/found-issues@/unrelated@}" "$INSTALL_RESULT $INSTALL_RESULT"; do
    run env INSTALL_RESULT="$result" bash "$HOME/install.bash"
    [ "$status" -ne 0 ]
    [ ! -e "$HOME/target" ]
  done
}
