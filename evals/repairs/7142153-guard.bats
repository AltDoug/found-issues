#!/usr/bin/env bats
setup() {
  exe="$PWD/bin/found-issues"
  export FOUND_ISSUES_AUTOFIX=off FOUND_ISSUES_SEGMENT_AUTOSYNC=off
  cd "$BATS_TEST_TMPDIR"
  git init -q -b main
  git config user.name Fixture
  git config user.email fixture@example.org
  mkdir -p docs src
  printf '1\n2\n3\n' > src/mod.lua
  git add src/mod.lua
  git commit -qm original
}
@test "reject a repeated misplaced flag while preserving ordinary flag mentions" {
  run "$exe" log --critical 'src/mod.lua:1 --critical — repeated'
  [[ "$status" == 2 && ! -s docs/found-issues.md ]]
  run "$exe" log --critical 'src/mod.lua:1 — show --critical in help'
  [[ "$status" == 0 ]]
  [[ "$(grep -c '^- ' docs/found-issues.md)" == 1 ]]
  grep -Eq '^- \[open\] \[!\] [0-9]{4}-[0-9]{2}-[0-9]{2} src/mod\.lua:1 — show --critical in help$' docs/found-issues.md
}
